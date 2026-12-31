//! The joint minimisation of a group's incremental potential (see `group.rs`).

use super::alone::Alone;
use super::coupled::Coupled;
use super::direction::{descend, evaluated, remake, residuals, spd_direction, takes_all};
use super::group::{Coupling, Member, states};
use super::lbfgs::Lbfgs;
use super::line_search::{Found, Searched, search};
use super::rigid_system::RigidSystem;
use super::solver::{Refactoring, STALLED, Scheme};
use creeer_math::glam::DVec3;
use std::time::Instant;

/// A joint solve refreshes the lagged quantities (friction's normal forces) this often before it has
/// converged with them, from this many tolerances off (3 mm). Converged to the last digit each time,
/// the first forces of a blow cost 7 rounds, and the next moved the bodies on by a hundred times as
/// much again (ADR-0135).
const EARLY: u32 = 2;
const NEARLY: f64 = 10_000.0;
/// A rough solve (`draft.rs`) stops this many tolerances off.
const ROUGHLY: f64 = 300.0;

/// The rounds a group of three or more loose bodies has: a rattling pile is cut off here, and goes
/// on in the next step.
const PILE_ROUNDS: u32 = 25;
/// The same where a structure is solved with what lies on it: cut off at 25, its joints were left
/// holding what was never there (ADR-0133), and Newton's method ends well before this (ADR-0135).
const JOINT_ROUNDS: u32 = 60;

/// So many rounds of a joint solve go by the matrix made last alone, forgetting what L-BFGS learnt with
/// the ones before. With Newton's own matrix they are enough, and what was learnt only spoils it.
/// Where they are not, the matrix lacks something (a structure's knows neither how far its members
/// have turned nor that they yield), and only L-BFGS learns it: forgetting on, a pole hauled at with
/// 2.5 kN was unsolved after 500 rounds, step after step, and its nail never broke (ADR-0135).
const NEWTONS: u32 = 10;

/// Newton/L-BFGS iterations with line search on the group's incremental potential, until
/// the estimated remaining error is below the tolerance. Returns whether it got there before
/// its `max_iterations` ran out. `scheme`: the step's. `draft`: it stops near the end already (`draft.rs`).
pub(super) fn minimise(
    members: &mut [Member<'_>],
    coupling: &mut dyn Coupling,
    scheme: Scheme,
    draft: bool,
) -> bool {
    let t = Instant::now();
    let mut gradient: Vec<Vec<DVec3>> = members
        .iter()
        .map(|(_, v)| vec![DVec3::ZERO; v.work.direction.len()])
        .collect();
    let mut objective = evaluated(members, coupling);
    for (s, v) in members.iter_mut() {
        v.update_turns(s);
    }
    residuals(members, coupling, &mut gradient);
    // A NaN compares false with everything: the line search would find no decrease and the
    // step would stop where it began, as if converged (a NaN dashpot did, F5).
    debug_assert!(objective.is_finite(), "the step's objective is {objective}");
    members[0].1.timings.residual += t.elapsed();
    // Where the search begins, not where the step did: the matrix is Newton's own from its first
    // round on (as `begin` leaves it, a blow's took three rounds more, ADR-0135).
    let on_structures = members.len() > 1 && members.iter().any(|(s, _)| !s.elements.is_empty());
    if on_structures {
        coupling.relinearise(&states(members));
    }
    let setup = crate::profile::start();
    let mut rigid: Vec<Option<[[f64; 6]; 6]>> = (0..members.len())
        .map(|m| {
            members[m]
                .1
                .rigid_matrix(members[m].0, coupling.rigid_stiffness(m))
        })
        .collect();
    // (Where a joint solve is to have all of the loose bodies, a system of their own is made only if
    // there is none after all: it took a joint solve's own time, for nothing, ADR-0164.)
    let jointly = on_structures && Coupled::has_all(&rigid);
    let mut system = (!jointly)
        .then(|| RigidSystem::new(members, coupling, &rigid))
        .flatten();
    // Structures take the contacts' stiffness into their matrix (refactorising only when
    // it changed materially, judged without the joints a joint solve takes exactly).
    let joints = Coupled::joints(members, coupling, &rigid, system.as_ref());
    for (m, (s, v)) in members.iter_mut().enumerate() {
        let blocks = coupling.node_stiffness(m);
        let mut air = s.dashpot_blocks(v.work.beta, v.work.dashpot_scale);

        air.extend(s.added_blocks(v.work.beta));
        let exempt: Vec<usize> = joints.iter().filter(|j| j.0 == m).map(|j| j.1).collect();
        // A joint solve is Newton's method proper only with the step's own matrix.
        let own = if joints.is_empty() { v.scheme } else { scheme };
        if !s.elements.is_empty() && v.use_contact_stiffness(s, (blocks, air), &exempt, own) {
            v.update_turns(s);
        }
    }
    // Rigid bodies resting on structures (including rigid piles): solved jointly with them.
    let mut coupled = Coupled::new(members, coupling, &rigid, system.as_ref());
    if takes_all(&coupled, &rigid) {
        system = None;
    } else if jointly {
        system = RigidSystem::new(members, coupling, &rigid);
    }
    setup.stop(crate::profile::Slot::Setup);
    let offsets: Vec<usize> = members
        .iter()
        .scan(0, |offset, (_, v)| {
            let start = *offset;
            *offset += v.work.direction.len();
            Some(start)
        })
        .collect();
    // Not below what the positions can resolve: a few roundings of the farthest coordinate (a
    // contact barely touching asked for 10⁻¹⁹ m, and the step went on to its 500th iteration).
    let far = members
        .iter()
        .flat_map(|(s, v)| s.position.iter().map(|p| *p + v.work.origin))
        .fold(1.0, |far: f64, p| far.max(p.abs().max_element()));
    let rigid_count = rigid.iter().filter(|r| r.is_some()).count();
    let (tolerance, max_iterations) = (
        members[0]
            .1
            .tolerance
            .min(coupling.tolerance())
            .max(4.0 * f64::EPSILON * far),
        match rigid_count {
            0..3 => members[0].1.max_iterations,
            _ if coupled.is_some() => members[0].1.max_iterations.min(JOINT_ROUNDS),
            _ => members[0].1.max_iterations.min(PILE_ROUNDS),
        },
    );
    let mut lbfgs = Lbfgs::default();
    let mut residual: Vec<DVec3> = members
        .iter()
        .flat_map(|(_, v)| v.work.direction.iter().copied())
        .collect();
    let mut direction = residual.clone();
    let (mut previous_move, mut previous_rate) = (f64::INFINITY, None);
    let mut lag_updates = 0;
    let mut early = 0;
    // Rigid bodies (including mixed groups with structures, G2P) take their contacts' stiffness
    // at each iteration's state into their matrices: Newton's method proper. Frozen at iteration 0
    // whenever a structure touched a pile, sliding/rocking bodies crept to the 500-iteration limit.
    let relinear = rigid.iter().any(Option::is_some);
    let mut refactored = false;
    let mut serves_not = false;
    // Whether a joint solve failed: the bodies' own matrices see this step through.
    let mut given_up = false;
    let mut converged = false;
    let mut alone = Alone::default();
    for iteration in 0..max_iterations {
        // (Not at the very end: within ten tolerances the last iterate's matrix serves as well,
        // and making it again cost a stack of crates a tenth of its step.)
        // Dense Schur coupled groups reuse their structures' fixed response (`Coupled::refill`).
        if relinear
            && iteration > 0
            && (previous_move > 10.0 * tolerance || serves_not)
            && coupling.relinearise(&states(members))
        {
            let timer = crate::profile::start();
            if coupled.is_some() && iteration - alone.rounds < NEWTONS {
                lbfgs.clear();
            }
            if let Some(m) = alone.body {
                let own = coupling.rigid_stiffness(m);
                rigid[m] = members[m].1.rigid_matrix(members[m].0, own);
            } else if let Some(c) = coupled.as_mut() {
                for (m, slot) in rigid.iter_mut().enumerate() {
                    *slot = members[m]
                        .1
                        .rigid_matrix(members[m].0, coupling.rigid_stiffness(m));
                }
                if !c.refill(members, coupling, &rigid) {
                    (coupled, given_up) = (None, true);
                }
                if system.is_some() || coupled.is_none() {
                    system = remake(system.take(), members, coupling, &mut rigid);
                }
            } else {
                system = remake(system.take(), members, coupling, &mut rigid);
                // Nothing lay on the structures when the search began (a block just lifted off a
                // deck: solved apart, one step took 233 rounds, ADR-0135), and now it does.
                if on_structures && !given_up {
                    coupled = Coupled::new(members, coupling, &rigid, system.as_ref());
                    if takes_all(&coupled, &rigid) {
                        system = None;
                    }
                }
            }
            timer.stop(crate::profile::Slot::Relinearise);
            #[cfg(feature = "profile")]
            if std::env::var_os("CREEER_CHECK_HESSIAN").is_some() {
                let label = format!("iteration {iteration}");
                super::hessian_check::check_all(members, coupling, &label);
            }
        }
        if lag_updates > 0 {
            crate::profile::add(crate::profile::Slot::LagIterations, 1);
        }
        let t = Instant::now();
        for (s, v) in members.iter_mut() {
            v.last_iterations += 1;
            v.iterations_total += 1;
            if v.refactoring == Refactoring::EveryIteration && !s.elements.is_empty() {
                v.refactor(s);
                v.update_turns(s);
                lbfgs.clear();
            }
        }
        let left = (&residual[..], &offsets[..]);
        if let Some(m) = alone.body
            && !Alone::descend(members, (m, rigid[m].as_ref()), left, &mut direction)
        {
            (alone.body, previous_move, previous_rate) = (None, f64::INFINITY, None);
            continue;
        }
        let mut spd_only = alone.body.is_none()
            && !descend(
                members,
                coupling,
                &rigid,
                (&mut system, &mut coupled),
                &mut lbfgs,
                left,
                &mut direction,
            );
        let mut longest;
        let mut attempt = 0;
        let searched = loop {
            if attempt == 1 {
                // Retry with per-member SPD preconditioner and drop ill-conditioned Schur coupling.
                spd_direction(members, &rigid, &residual, &offsets, &mut direction);
                lbfgs.clear();
                (coupled, given_up) = (None, true);
                spd_only = true;
            }
            let mut offset = 0;
            for (_, v) in members.iter_mut() {
                let len = v.work.direction.len();
                v.work
                    .direction
                    .copy_from_slice(&direction[offset..offset + len]);
                offset += len;
            }
            if attempt == 0 {
                members[0].1.timings.solve += t.elapsed();
            }
            longest = direction.iter().map(|d| d.length()).fold(0.0, f64::max);

            let t = Instant::now();
            let along = (&residual[..], &direction[..], &offsets[..]);
            let searched = search(
                members,
                coupling,
                along,
                objective,
                (attempt == 1, relinear),
                coupled.is_some() && longest < tolerance,
            );
            members[0].1.timings.objective += t.elapsed();
            let blown_up = iteration == 0 && longest > 1.0 && searched.slope < -10.0;
            if searched.found.is_some() || spd_only || !blown_up || attempt == 1 {
                break searched;
            }
            attempt = 1;
        };
        let Searched {
            alpha,
            first,
            found,
            ..
        } = searched;
        let Some(Found {
            value,
            own,
            each,
            forces,
        }) = found
        else {
            if alone.body.take().is_some() {
                (previous_move, previous_rate) = (f64::INFINITY, None);
                continue;
            }
            // At minimum to machine precision: refresh lagged friction before stopping.
            if lag_updates == 3 || !coupling.update_lag(&states(members)) {
                (converged, members[0].1.stalled) = (true, longest > STALLED * tolerance);
                break;
            }
            lag_updates += 1;
            objective = evaluated(members, coupling);
            residuals(members, coupling, &mut gradient);
            residual = members
                .iter()
                .flat_map(|(_, v)| v.work.direction.iter().copied())
                .collect();
            (previous_move, previous_rate) = (f64::INFINITY, None);
            lbfgs.clear();
            continue;
        };
        objective = value;
        let mut lag_changed = false;
        for ((s, v), at) in members.iter_mut().zip(each) {
            (v.work.current_own, v.work.current_elastic) = at;
            std::mem::swap(&mut s.position, &mut v.work.trial_x);
            std::mem::swap(&mut s.orientation, &mut v.work.trial_q);
        }
        // Estimate remaining error from step convergence rate ρ (ignoring line-search cuts).
        let moved = alpha * longest;
        let rate = previous_move.is_finite().then(|| moved / previous_move);
        #[allow(clippy::float_cmp)] // the full step, exactly
        let shortened = alpha != 1.0;
        let remaining = match rate {
            _ if shortened => longest,
            Some(r) if r < 0.5 && previous_rate.is_none_or(|p| p < 0.5) => moved * r / (1.0 - r),
            _ => moved,
        };
        serves_not = shortened || rate.is_some_and(|r| r > 0.5);
        (previous_move, previous_rate) = (moved, rate);
        let by_itself = alone.body.is_some();
        if by_itself && alone.there(remaining / tolerance) {
            (alone.body, previous_move, previous_rate) = (None, f64::INFINITY, None);
            lbfgs.clear();
        } else if !by_itself {
            alone.after_all(
                coupled.as_ref(),
                (&direction, &offsets),
                remaining / tolerance,
            );
        }
        if draft && !by_itself && remaining < ROUGHLY * tolerance {
            break;
        }
        if !by_itself && remaining < tolerance {
            // Converged with the lagged quantities: refresh them (at most 3 times) and go on
            // if they moved (IPC's lagged friction iterations).
            if lag_updates == 3 || !coupling.update_lag(&states(members)) {
                converged = true;
                break;
            }
            crate::profile::add(crate::profile::Slot::LagUpdates, 1);
            lag_updates += 1;
            objective = own + coupling.energy(&states(members));
            lag_changed = true;
            (previous_move, previous_rate) = (f64::INFINITY, None);
            lbfgs.clear();
        } else if coupled.is_some() && early < EARLY && remaining < NEARLY * tolerance {
            // Near the minimum already: where it is depends on the lagged quantities more than on
            // the rest of the way there. (The refreshes above, and where a step ends, stay.)
            early += 1;
            if coupling.update_lag(&states(members)) {
                (previous_move, previous_rate) = (f64::INFINITY, None);
            }
            objective = own + coupling.energy(&states(members));
            lag_changed = true;
            lbfgs.clear();
        }
        // (Backtracking, not a step stopped where a contact closes, says the matrix is off.)
        if alpha < 0.25 * first && !refactored && !by_itself {
            refactored = true;
            let mut any_refactored = false;
            for (s, v) in members.iter_mut() {
                if v.refactoring == Refactoring::WhenSlow && !s.elements.is_empty() {
                    v.refactor(s);
                    v.update_turns(s);
                    any_refactored = true;
                }
            }
            if any_refactored && coupled.is_some() {
                coupled = Coupled::new(members, coupling, &rigid, system.as_ref());
            }
            lbfgs.clear();
        }
        let t = Instant::now();
        for (s, v) in members.iter_mut() {
            // (Where the search computed the forces, only the per-node sums remain to be done.)
            if forces {
                v.work.gather(s);
            } else {
                v.work.residual(s);
            }
        }
        residuals(members, coupling, &mut gradient);
        let new: Vec<DVec3> = members
            .iter()
            .flat_map(|(_, v)| v.work.direction.iter().copied())
            .collect();
        let change = residual
            .iter()
            .zip(&new)
            .map(|(old, new)| *old - *new)
            .collect();
        residual = new;
        if !lag_changed && !by_itself {
            let step = direction.iter().map(|d| *d * alpha).collect();
            lbfgs.push(step, change);
        }
        members[0].1.timings.residual += t.elapsed();
    }
    converged
}
