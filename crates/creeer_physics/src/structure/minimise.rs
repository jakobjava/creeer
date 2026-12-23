//! The joint minimisation of a group's incremental potential (see `group.rs`).

use super::coupled::Coupled;
use super::group::{Coupling, Member, states, trial_states};
use super::lbfgs::Lbfgs;
use super::rigid_system::RigidSystem;
use super::solver::{Refactoring, STALLED};
use creeer_math::glam::DVec3;
use std::time::Instant;

/// The member's residual (−β²·∇G, fixed axes zeroed) including the coupling's forces.
fn residuals(members: &mut [Member<'_>], coupling: &dyn Coupling, gradient: &mut [Vec<DVec3>]) {
    for g in gradient.iter_mut() {
        g.fill(DVec3::ZERO);
    }
    coupling.add_gradient(&states(members), gradient);
    for ((s, v), g) in members.iter_mut().zip(gradient.iter()) {
        let scale = v.work.beta * v.work.beta;
        for (block, (d, g)) in v.work.direction.iter_mut().zip(g).enumerate() {
            *d -= *g * s.block_mask(block) * scale;
        }
    }
}

/// The rigid bodies' matrices made again with the coupling's stiffness, and their joint system
/// (`old` its last).
fn remake(
    old: Option<RigidSystem>,
    members: &[Member<'_>],
    coupling: &dyn Coupling,
    rigid: &mut [Option<[[f64; 6]; 6]>],
) -> Option<RigidSystem> {
    for (m, slot) in rigid.iter_mut().enumerate() {
        *slot = members[m]
            .1
            .rigid_matrix(members[m].0, coupling.rigid_stiffness(m));
    }
    RigidSystem::again(old, members, coupling, rigid)
}

/// Each member's own positive-definite preconditioned direction (fallback when a coupled
/// or L-BFGS direction goes uphill or fails line search).
fn spd_direction(
    members: &mut [Member<'_>],
    rigid: &[Option<[[f64; 6]; 6]>],
    residual: &[DVec3],
    offsets: &[usize],
    direction: &mut [DVec3],
) {
    direction.copy_from_slice(residual);
    for (m, ((s, v), matrix)) in members.iter_mut().zip(rigid).enumerate() {
        let range = offsets[m]..offsets[m] + v.work.direction.len();
        v.precondition(s, &mut direction[range], matrix.as_ref());
    }
}

/// How far `direction` goes down the objective: the residual (the negative gradient) along it.
fn downhill(residual: &[DVec3], direction: &[DVec3]) -> f64 {
    residual.iter().zip(direction).map(|(r, d)| r.dot(*d)).sum()
}

/// Newton/L-BFGS iterations with line search on the group's incremental potential, until
/// the estimated remaining error is below the tolerance. Returns whether it got there before
/// its `max_iterations` ran out.
pub(super) fn minimise(members: &mut [Member<'_>], coupling: &mut dyn Coupling) -> bool {
    let t = Instant::now();
    let mut gradient: Vec<Vec<DVec3>> = members
        .iter()
        .map(|(_, v)| vec![DVec3::ZERO; v.work.direction.len()])
        .collect();
    let mut objective = coupling.energy(&states(members));
    for (s, v) in members.iter_mut() {
        let (g, elastic) = v.work.evaluate(s, false, true);
        objective += g;
        v.work.current_elastic = elastic;
        v.work.gather(s);
        v.update_turns(s);
    }
    residuals(members, coupling, &mut gradient);
    // A NaN compares false with everything: the line search would find no decrease and the
    // step would stop where it began, as if converged (a NaN dashpot did, F5).
    debug_assert!(objective.is_finite(), "the step's objective is {objective}");
    members[0].1.timings.residual += t.elapsed();
    let setup = crate::profile::start();
    let mut rigid: Vec<Option<[[f64; 6]; 6]>> = (0..members.len())
        .map(|m| {
            members[m]
                .1
                .rigid_matrix(members[m].0, coupling.rigid_stiffness(m))
        })
        .collect();
    let mut system = RigidSystem::new(members, coupling, &rigid);
    // Structures take the contacts' stiffness into their matrix (refactorising only when
    // it changed materially, judged without the joints a joint solve takes exactly).
    let joints = Coupled::joints(members, coupling, &rigid, system.as_ref());
    for (m, (s, v)) in members.iter_mut().enumerate() {
        let blocks = coupling.node_stiffness(m);
        let mut air = s.dashpot_blocks(v.work.beta, v.work.dashpot_scale);

        air.extend(s.added_blocks(v.work.beta));
        let exempt: Vec<usize> = joints.iter().filter(|j| j.0 == m).map(|j| j.1).collect();
        if !s.elements.is_empty() && v.use_contact_stiffness(s, (blocks, air), &exempt) {
            v.update_turns(s);
        }
    }
    // Rigid bodies resting on structures (including rigid piles): solved jointly with them.
    let mut coupled = Coupled::new(members, coupling, &rigid, system.as_ref());
    if coupled.as_ref().is_some_and(|c| {
        rigid
            .iter()
            .enumerate()
            .all(|(m, r)| r.is_none() || c.contains(m))
    }) {
        system = None;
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
        .flat_map(|(s, _)| s.position.iter())
        .fold(1.0, |far: f64, p| far.max(p.abs().max_element()));
    let rigid_count = rigid.iter().filter(|r| r.is_some()).count();
    let (tolerance, max_iterations) = (
        members[0]
            .1
            .tolerance
            .min(coupling.tolerance())
            .max(4.0 * f64::EPSILON * far),
        if rigid_count >= 3 {
            members[0].1.max_iterations.min(25)
        } else {
            members[0].1.max_iterations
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
    // Rigid bodies (including mixed groups with structures, G2P) take their contacts' stiffness
    // at each iteration's state into their matrices: Newton's method proper. Frozen at iteration 0
    // whenever a structure touched a pile, sliding/rocking bodies crept to the 500-iteration limit.
    let relinear = rigid.iter().any(Option::is_some);
    let mut refactored = false;
    let mut converged = false;
    for iteration in 0..max_iterations {
        // (Not at the very end: within ten tolerances the last iterate's matrix serves as well,
        // and making it again cost a stack of crates a tenth of its step.)
        // Dense Schur coupled groups reuse their fixed A_s⁻¹·E columns (`Coupled::refill`).
        if relinear
            && iteration > 0
            && previous_move > 10.0 * tolerance
            && coupling.relinearise(&states(members))
        {
            let timer = crate::profile::start();
            if let Some(c) = coupled.as_mut() {
                for (m, slot) in rigid.iter_mut().enumerate() {
                    *slot = members[m]
                        .1
                        .rigid_matrix(members[m].0, coupling.rigid_stiffness(m));
                }
                if !c.refill(members, coupling, &rigid) {
                    coupled = None;
                }
                if system.is_some() || coupled.is_none() {
                    system = remake(system.take(), members, coupling, &mut rigid);
                }
            } else {
                system = remake(system.take(), members, coupling, &mut rigid);
            }
            timer.stop(crate::profile::Slot::Relinearise);
            #[cfg(feature = "profile")]
            if std::env::var_os("CREEER_CHECK_HESSIAN").is_some() {
                let label = format!("iteration {iteration}");
                super::hessian_check::check(members, coupling, &label);
                super::hessian_check::check_own(members, coupling, &label);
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
        direction.copy_from_slice(&residual);
        lbfgs.direction(&mut direction, |all| {
            let kept = coupled.as_ref().map(|c| c.residuals(all, &offsets));
            for (m, ((s, v), matrix)) in members.iter_mut().zip(&rigid).enumerate() {
                if system.as_ref().is_some_and(|j| j.contains(m))
                    || coupled.as_ref().is_some_and(|c| c.contains(m))
                {
                    continue;
                }
                let range = offsets[m]..offsets[m] + v.work.direction.len();
                v.precondition(s, &mut all[range], matrix.as_ref());
            }
            if let Some(joint) = system.as_mut() {
                joint.solve(all, &offsets);
            }
            if let (Some(c), Some(kept)) = (coupled.as_ref(), kept.as_ref()) {
                c.solve(all, kept, &offsets);
            }
        });
        // Guard against uphill coupled/L-BFGS directions (which would fail line search and
        // falsely read as convergence, freezing the group): fall back to each member's SPD matrix.
        let mut spd_only = false;
        if downhill(&residual, &direction) <= 0.0 {
            spd_direction(members, &rigid, &residual, &offsets, &mut direction);
            lbfgs.clear();
            spd_only = true;
        }
        let mut accepted = None;
        let (mut alpha, mut first_alpha, mut longest) = (1.0, 1.0, 0.0);
        for attempt in 0..2 {
            if attempt == 1 {
                // Retry with per-member SPD preconditioner and drop ill-conditioned Schur coupling.
                spd_direction(members, &rigid, &residual, &offsets, &mut direction);
                lbfgs.clear();
                coupled = None;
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

            // Line search on the total.
            let t = Instant::now();
            // The first trial goes as far as the first contact now open closes, if short of 1.
            alpha = coupling
                .closing(&states(members), &direction, &offsets)
                .map_or(1.0, |a| a.clamp(1e-3, 1.0));
            first_alpha = alpha;
            let min_alpha = if attempt == 0 {
                1.0 / 4096.0
            } else {
                (first_alpha / 4096.0).max(1e-12)
            };
            let beta = members[0].1.work.beta;
            let slope = -downhill(&residual, &direction) / (beta * beta);
            for halving in 0..=12 {
                crate::profile::add(crate::profile::Slot::Trials, 1);
                let mut members_value = 0.0;
                let mut elastic = Vec::with_capacity(members.len());
                for (s, v) in members.iter_mut() {
                    v.work.set_trial(s, alpha);
                    let (g, e) = v.work.evaluate(s, true, halving == 0);
                    members_value += g;
                    elastic.push(e);
                }
                let value = members_value + coupling.energy(&trial_states(members));
                #[allow(clippy::float_cmp)] // the full step, no higher
                if value < objective || (value == objective && halving == 0) {
                    accepted = Some((value, members_value, elastic, halving == 0));
                    break;
                }
                let curve = (value - objective - slope * alpha) / (alpha * alpha);
                let back = if curve > 0.0 && slope < 0.0 {
                    -slope / (2.0 * curve)
                } else {
                    0.5 * alpha
                };
                alpha = back.clamp(0.1 * alpha, 0.5 * alpha);
                if alpha < min_alpha {
                    break;
                }
            }
            members[0].1.timings.objective += t.elapsed();
            let blown_up = iteration == 0 && longest > 1.0 && slope < -10.0;
            if accepted.is_some() || spd_only || !blown_up {
                break;
            }
        }
        let Some((value, members_value, elastic, first_trial)) = accepted else {
            // At minimum to machine precision: refresh lagged friction before stopping.
            if lag_updates == 3 || !coupling.update_lag(&states(members)) {
                (converged, members[0].1.stalled) = (true, longest > STALLED * tolerance);
                break;
            }
            lag_updates += 1;
            objective = coupling.energy(&states(members));
            for (s, v) in members.iter_mut() {
                let (g, elastic) = v.work.evaluate(s, false, true);
                objective += g;
                v.work.current_elastic = elastic;
                v.work.gather(s);
            }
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
        let own = members_value;
        let mut lag_changed = false;
        for ((s, v), e) in members.iter_mut().zip(elastic) {
            v.work.current_elastic = e;
            std::mem::swap(&mut s.position, &mut v.work.trial_x);
            std::mem::swap(&mut s.orientation, &mut v.work.trial_q);
        }
        // Estimate remaining error from step convergence rate ρ (ignoring line-search cuts).
        let moved = alpha * longest;
        let rate = previous_move.is_finite().then(|| moved / previous_move);
        #[allow(clippy::float_cmp)] // the full step, exactly
        let remaining = match rate {
            _ if alpha != 1.0 => longest,
            Some(r) if r < 0.5 && previous_rate.is_none_or(|p| p < 0.5) => moved * r / (1.0 - r),
            _ => moved,
        };
        (previous_move, previous_rate) = (moved, rate);
        if remaining < tolerance {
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
        }
        // (Backtracking, not a step stopped where a contact closes, says the matrix is off.)
        if alpha < 0.25 * first_alpha && !refactored {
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
        let step: Vec<DVec3> = direction.iter().map(|d| *d * alpha).collect();
        for (s, v) in members.iter_mut() {
            // The line search computed the forces at its first trial: if that was
            // accepted, only the per-node sums remain to be done.
            if first_trial {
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
        if !lag_changed {
            lbfgs.push(step, change);
        }
        members[0].1.timings.residual += t.elapsed();
    }
    converged
}
