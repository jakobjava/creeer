//! Stepping several structures together, coupled by extra energy terms (contacts).
//!
//! The group's incremental potential is the sum of every member's own G plus the coupling
//! energy; it is minimised jointly (L-BFGS over all members, line search on the total).
//! Each member keeps its own preconditioner: its factorised matrix (co-rotated per node),
//! or for a rigid body (one node, no members) a dense 6×6 matrix that includes the
//! coupling's stiffness on that body.

use super::Structure;
use super::booked::{Start, acting, give, unbooked_work};
pub use super::coupling::{Coupling, MemberState, NoCoupling, NodeCoupling, StepInfo};
use super::minimise::minimise;
use super::owed;
use super::solver::{ImplicitSolver, Scheme, Timings};
use creeer_math::glam::{DQuat, DVec3};
use std::time::Instant;

/// One structure and its solver.
pub type Member<'a> = (&'a mut Structure, &'a mut ImplicitSolver);

pub(super) fn states<'a>(members: &'a [Member<'_>]) -> Vec<MemberState<'a>> {
    members
        .iter()
        .map(|(s, _)| MemberState {
            position: &s.position,
            orientation: &s.orientation,
        })
        .collect()
}

pub(super) fn trial_states<'a>(members: &'a [Member<'_>]) -> Vec<MemberState<'a>> {
    members
        .iter()
        .map(|(_, v)| MemberState {
            position: &v.work.trial_x,
            orientation: &v.work.trial_q,
        })
        .collect()
}

/// Energy may rise by this fraction of the energy in motion before the guard rejects a step
/// (rounding, Newmark's bounded energy oscillation, and its second-order error in fields that
/// vary in space): the kinetic and elastic energy before or after the step, whichever is
/// larger, but of the contacts' and struts' energy (found or set anew each step) only what it
/// changed by in the step (`step_group_with`).
const ENERGY_SLACK: f64 = 1.0e-3;

/// Total energy (kinetic, elastic, potential of gravity and loads, coupling), its kinetic +
/// elastic part less the coupling's energy held under weight (`Coupling::elastic_and_held`),
/// and that. Member elastic energies come
/// from the last minimisation when it has `just_minimised` the members, or when the state
/// is unchanged since (checked bit for bit). Right after a minimisation only its value is right: the step's plastic flow is not
/// yet permanent, and the members' own elastic energy would count it as stored.
fn group_energy(
    members: &[Member<'_>],
    coupling: &dyn Coupling,
    just_minimised: bool,
) -> (f64, f64, f64) {
    let mut total = (0.0, 0.0);
    for (s, v) in members {
        let unchanged =
            just_minimised || (s.position == v.snapshot.end_x && s.orientation == v.snapshot.end_q);
        let elastic = if unchanged {
            v.work.current_elastic
        } else {
            s.elastic_energy()
        };
        let (kinetic, potential) = s.node_energy();
        total.0 += kinetic + elastic + potential;
        total.1 += kinetic + elastic;
    }
    let (coupled, held) = coupling.elastic_and_held(&states(members));
    (total.0 + coupled, total.1 + coupled - held, held)
}

/// Advances every member by one step of its solver, solving them jointly with `coupling`.
/// All members must use the same scheme, time step and substeps.
///
/// # Panics
/// If the members' solvers differ in scheme or time step.
pub fn step_group(members: &mut [Member<'_>], coupling: &mut dyn Coupling) {
    step_group_with(members, coupling, None);
}

/// Like [`step_group`], with every substep using `scheme` instead of the solvers' own one
/// (backward Euler for impacts: see `world::impact`).
///
/// # Panics
/// If the members' solvers differ in scheme or time step.
pub fn step_group_with(
    members: &mut [Member<'_>],
    coupling: &mut dyn Coupling,
    scheme: Option<Scheme>,
) {
    let _scope = creeer_core::profile::scope("structure step");
    let start = Instant::now();
    let Some((_, first)) = members.first() else {
        return;
    };
    let (own, h, substeps, guard) = (first.scheme, first.h, first.substeps, first.energy_guard);
    let scheme = scheme.unwrap_or(own);
    for (_, v) in members.iter_mut() {
        #[allow(clippy::float_cmp)] // the very same time step, not a close one
        let same = v.scheme == own && v.h == h && v.substeps == substeps;
        assert!(same, "one time step per group");
        v.last_iterations = 0;
        v.timings = Timings::default();
    }
    let mut solved = true;
    for _ in 0..substeps {
        // The scheme the substep is taken by in the end (a fallback's, if the guard redid it).
        let mut used = scheme;
        if guard {
            let t = Instant::now();
            let (before, active, held) = group_energy(members, coupling, false);
            // What the coupling, found anew, holds beyond what the last step left in it (a
            // crate's faces fitted again to the curved ground under them: a millijoule a step
            // that kept it rocking for good, F6) is no one's. It may not become motion, and no
            // scheme undoes it: it is taken from the kinetic energy without redoing the step.
            // (Only for bodies where the last step left them: one set down elsewhere since has
            // contacts the last step never had.)
            let left = coupling.carried().filter(|_| {
                members.iter().all(|(s, v)| {
                    s.position == v.snapshot.end_x && s.orientation == v.snapshot.end_q
                })
            });
            let surplus = left.map_or(0.0, |left| {
                (coupling.found_energy(&states(members)) - left).max(0.0)
            });
            // What the contacts of bodies new to the world held when first found pressed in
            // never existed either (`Coupling::owed`; 222 MJ in a man's head laid out inside the
            // crate that felled him, G2.11): the step may count only what they still hold at its
            // end, and the velocity the overlap gives is taken back (`owed.rs`).
            let owed = coupling.owed(&states(members));
            let starts = if owed > 0.0 {
                owed::velocities(members)
            } else {
                Vec::new()
            };
            for (s, v) in members.iter_mut() {
                v.save(s);
            }
            // Whether any load or torque does work the loads' potential misses.
            let acting = members.iter().any(|(s, v)| acting(s, v)) || coupling.driven();
            let start: Vec<Start> = if acting {
                members
                    .iter()
                    .map(|(s, v)| {
                        (
                            s.position.clone(),
                            s.orientation.clone(),
                            v.dashpot_end.clone(),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            // The energy after a substep by `scheme`, less the work the loads' potential misses
            // and the work of the coupling's moved points (`driven`).
            let net = |members: &[Member<'_>], energy: f64, scheme: Scheme, driven: f64| {
                if acting {
                    energy - unbooked_work(members, &start, scheme) - driven
                } else {
                    energy
                }
            };
            members[0].1.timings.guard += t.elapsed();
            let mut converged = substep(members, coupling, scheme);
            let t = Instant::now();
            let (after, active_after, held_after) = group_energy(members, coupling, true);
            let after = net(members, after, scheme, coupling.driven_work());
            members[0].1.timings.guard += t.elapsed();
            // The slack scales with the energy in motion before or after the step, whichever
            // is larger: a body starting from rest in a varying field (planet gravity) makes
            // a genuine second-order energy error that the 1 nJ floor alone would reject. Of
            // the contacts' elastic energy only what the step changed is in motion: the rest
            // is the bodies' weight held on them. Taken whole, it let an 82 kg log lying across
            // another gain up to 62 µJ a step (a thousandth of the 62 mJ its contacts held),
            // more than the 0.2 mJ of its rocking lost to its dashpots, and it rocked at
            // 5–16 mrad/s for good, five times their damping no matter (ADR-0024, "G2.0: at
            // rest"). A ball's bounce or a crate's landing changes it by as much as it holds. So
            // with the struts, set anew each step under a weight as contacts are found anew:
            // whole, a player's legs holding 82 J under it and a 125 kg trunk lying across it
            // let in 82 mJ a step, and the trunk rocked at 1–3 mrad/s for good. (By their
            // change alone, before the loads BDF2 carries were booked, `booked.rs`, a thousand
            // more of the builders' walking steps were redone: their most work 1,312 → 2,801.)
            // The joints' drives count whole.
            // (With nothing owed, `target` is `before` bit for bit.)
            let owed_now = |members: &[Member<'_>], coupling: &mut dyn Coupling| {
                if owed > 0.0 {
                    coupling.owed(&states(members))
                } else {
                    0.0
                }
            };
            let owed_after = owed_now(members, coupling);
            let moving =
                active.max(active_after) + ((held_after - owed_after) - (held - owed)).abs();
            let limit = |target: f64| target + ENERGY_SLACK * moving + 1e-9;
            let mut target = before - owed + owed_after;
            let remove = |members: &mut [Member<'_>], excess: f64| {
                if owed > 0.0 {
                    owed::remove_gained(members, &starts, excess);
                } else {
                    remove_kinetic(members, excess);
                }
            };
            let (mut after, mut removed) = (after, false);
            let mut final_owed = owed_after;
            if after > limit(target) {
                // Fall back to ever more dissipative schemes; in non-convex contact situations
                // even BDF2 can gain a little. As a last resort the excess is taken from the
                // kinetic energy.
                let fallbacks: &[Scheme] = match scheme {
                    Scheme::Newmark => &[Scheme::Bdf2, Scheme::BackwardEuler],
                    Scheme::Bdf2 => &[Scheme::BackwardEuler],
                    Scheme::BackwardEuler => &[],
                };
                for &fallback in fallbacks {
                    for (s, v) in members.iter_mut() {
                        v.restore(s);
                        v.fallbacks += 1;
                    }
                    converged = substep(members, coupling, fallback);
                    used = fallback;
                    final_owed = owed_now(members, coupling);
                    target = before - owed + final_owed;
                    let energy = group_energy(members, coupling, true).0;
                    after = net(members, energy, fallback, coupling.driven_work());
                    if after <= limit(target) {
                        break;
                    }
                }
                if after > limit(target) {
                    remove(members, after - target);
                    (after, removed) = (target, true);
                }
            }
            if owed > 0.0 {
                let mass: f64 = members.iter().map(|(s, _)| s.total_mass()).sum();
                if final_owed > 100.0 && final_owed > mass {
                    for (_, v) in members.iter_mut() {
                        v.still_owed = true;
                    }
                }
            }
            if after > limit(target) - surplus {
                remove(members, after - (target - surplus));
                removed = true;
            }
            // Velocities scaled down leave a joint whose points are moved out of step with
            // them (its load stopped, its point going on): projected again (G1.4f).
            if removed && coupling.driven() {
                coupling.project(members);
            }
            for (s, v) in members.iter_mut() {
                v.snapshot.end_x.clone_from(&s.position);
                v.snapshot.end_q.clone_from(&s.orientation);
            }
            // A solve that ran out of iterations ends at no minimum: what its contacts hold
            // from here on is owed (`Coupling::owe_all`). It left a pile of crates, a fallen man
            // and a bridge's pieces pressed into each other, and the next substeps found up to
            // 233 GJ in their contacts and threw them apart at kilometres a second (G2.11).
            solved = converged;
        } else {
            solved = substep(members, coupling, scheme);
        }
        if !solved {
            coupling.owe_all();
        }
        // What the next substep's prediction carries: these loads.
        for (s, v) in members.iter_mut() {
            give(s, v, used);
            v.previous_load.clone_from(&s.load);
            v.previous_torque.clone_from(&s.torque);
        }
    }
    let timer = crate::profile::start();
    // Plastic flow and fracture, on the converged state only: where the iterations ran out, or the
    // search ended far from the minimum, the members' strains are the solve's error, not their
    // loads'. (A bench's planks broke at their nailed ends as a 0.8 kg board was laid on them: a
    // stub 12 mm long, nothing on it, was left turned by 3 mrad; 2026-12-23.) The next step goes on
    // from there, and what is truly overloaded breaks then.
    let arrived = !members[0].1.stalled;
    for (s, v) in members.iter_mut() {
        if !solved {
            v.last_yielding = super::Yielding::default();
            continue;
        }
        let (yielding, wanted) = s.yield_members(&v.work, arrived);
        v.wanted.extend(wanted);
        if yielding.yielded > 0 {
            // The elastic energy remembered for the energy guard is no longer valid.
            v.snapshot.end_x.clear();
        }
        if yielding.broke > 0 {
            v.refactor(s);
        }
        v.plastic_work += yielding.work;
        v.last_yielding = yielding;
    }
    members[0].1.timings.total = start.elapsed();
    timer.stop(crate::profile::Slot::Yield);
    {
        use crate::profile::{Slot, add};
        let t = members[0].1.timings;
        let ns = |d: std::time::Duration| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX);
        add(Slot::GroupSteps, u64::from(substeps));
        let most = members
            .iter()
            .map(|(_, v)| v.last_iterations)
            .max()
            .unwrap_or(0);
        add(Slot::Iterations, u64::from(most));
        for (slot, d) in [
            (Slot::Guard, t.guard),
            (Slot::Predict, t.predict),
            (Slot::Residual, t.residual),
            (Slot::Objective, t.objective),
            (Slot::Solve, t.solve),
        ] {
            add(slot, ns(d));
        }
    }
}

fn substep(members: &mut [Member<'_>], coupling: &mut dyn Coupling, scheme: Scheme) -> bool {
    let t = Instant::now();
    let start: Vec<(Vec<DVec3>, Vec<DQuat>)> = members
        .iter()
        .map(|(s, _)| (s.position.clone(), s.orientation.clone()))
        .collect();
    // The history before the prediction moves it on.
    let previous: Vec<(Vec<DVec3>, Vec<DQuat>)> = members
        .iter()
        .map(|(_, v)| (v.previous_x.clone(), v.previous_q.clone()))
        .collect();
    for (s, v) in members.iter_mut() {
        v.begin_substep(s, scheme);
    }
    let start_states: Vec<MemberState<'_>> = start
        .iter()
        .map(|(x, q)| MemberState {
            position: x,
            orientation: q,
        })
        .collect();
    let hat: Vec<MemberState<'_>> = members
        .iter()
        .map(|(_, v)| MemberState {
            position: &v.work.x_hat,
            orientation: &v.work.q_hat,
        })
        .collect();
    let previous_states: Vec<MemberState<'_>> = previous
        .iter()
        .map(|(x, q)| MemberState {
            position: x,
            orientation: q,
        })
        .collect();
    let (beta, h) = (members[0].1.work.beta, members[0].1.h);
    coupling.begin(&StepInfo {
        beta,
        h,
        start: &start_states,
        hat: &hat,
        previous: &previous_states,
        tau: members[0].1.work.tau,
    });
    members[0].1.timings.predict += t.elapsed();
    members[0].1.stalled = false;
    super::start::lower(members, coupling, &start);
    let converged = minimise(members, coupling);
    for (s, v) in members.iter_mut() {
        v.unconverged |= !converged;
        v.finish_substep(s);
    }
    coupling.project(members);
    converged
}

/// Scales all velocities of the group so that its kinetic energy drops by `excess`.
pub(super) fn remove_kinetic(members: &mut [Member<'_>], excess: f64) {
    let kinetic: f64 = members.iter().map(|(s, _)| s.node_energy().0).sum();
    if kinetic <= 0.0 {
        return;
    }
    let factor = ((kinetic - excess).max(0.0) / kinetic).sqrt();
    for (s, _) in members.iter_mut() {
        for v in s.velocity.iter_mut().chain(s.angular_velocity.iter_mut()) {
            *v *= factor;
        }
    }
}
