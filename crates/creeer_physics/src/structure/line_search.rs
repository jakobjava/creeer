//! How far a round of the group's minimisation goes along its direction (`minimise.rs`).

use super::group::{Coupling, Member, states, trial_states};
use creeer_math::glam::DVec3;

/// A place along the direction where the objective is lower.
pub(super) struct Found {
    /// The objective there, and the members' own part of it.
    pub value: f64,
    pub own: f64,
    /// Each member's part, and its elastic energy there.
    pub each: Vec<(f64, f64)>,
    /// Whether the members' forces there are known (the first trial computes them).
    pub forces: bool,
}

/// What a line search found.
pub(super) struct Searched {
    /// How far it went, and how far it first tried: to the first contact that closes, or all the
    /// way.
    pub alpha: f64,
    pub first: f64,
    /// The objective's slope along the direction.
    pub slope: f64,
    pub found: Option<Found>,
}

/// How far `direction` goes down the objective: the residual (the negative gradient) along it.
pub(super) fn downhill(residual: &[DVec3], direction: &[DVec3]) -> f64 {
    residual.iter().zip(direction).map(|(r, d)| r.dot(*d)).sum()
}

/// The members `alpha` along their directions, tried.
fn trial(members: &mut [Member<'_>], coupling: &dyn Coupling, alpha: f64, forces: bool) -> Found {
    let mut own = 0.0;
    let mut each = Vec::with_capacity(members.len());
    for (s, v) in members.iter_mut() {
        let at = if v.work.direction.iter().all(|d| *d == DVec3::ZERO) {
            // Where it is, it is known already (`alone.rs`).
            v.work.trial_x.copy_from_slice(&s.position);
            v.work.trial_q.copy_from_slice(&s.orientation);
            (v.work.current_own, v.work.current_elastic)
        } else {
            v.work.set_trial(s, alpha);
            v.work.evaluate(s, true, forces)
        };
        own += at.0;
        each.push(at);
    }
    Found {
        value: own + coupling.energy(&trial_states(members)),
        own,
        each,
        forces,
    }
}

/// Searches along `direction` for a place lower than `objective`. `fallback`: the direction is each
/// member's own (`minimise.rs`), and may be cut shorter. `newton`: the matrix is the objective's own
/// at the state, contacts and all. `arrived`: the whole step is shorter than the tolerance; then it
/// is taken or not, but not cut: a shorter one is lower by less than rounding shows, and looking for
/// it took a fifth of a blow's tick (ADR-0135).
pub(super) fn search(
    members: &mut [Member<'_>],
    coupling: &dyn Coupling,
    (residual, direction, offsets): (&[DVec3], &[DVec3], &[usize]),
    objective: f64,
    (fallback, newton): (bool, bool),
    arrived: bool,
) -> Searched {
    // The first trial goes as far as the first contact now open closes, if short of 1.
    let mut alpha = coupling
        .closing(&states(members), direction, offsets)
        .map_or(1.0, |a| a.clamp(1e-3, 1.0));
    let first = alpha;
    let least = if fallback {
        (first / 4096.0).max(1e-12)
    } else {
        1.0 / 4096.0
    };
    let beta = members[0].1.work.beta;
    let slope = -downhill(residual, direction) / (beta * beta);
    let mut found = None;
    let mut higher = None;
    for halving in 0..=12 {
        crate::profile::add(crate::profile::Slot::Trials, 1);
        let at = trial(members, coupling, alpha, halving == 0);
        #[allow(clippy::float_cmp)] // the full step, no higher
        if at.value < objective || (at.value == objective && halving == 0) {
            found = Some(at);
            break;
        }
        if arrived {
            break;
        }
        higher = Some(alpha);
        let curve = (at.value - objective - slope * alpha) / (alpha * alpha);
        let back = if curve > 0.0 && slope < 0.0 {
            -slope / (2.0 * curve)
        } else {
            0.5 * alpha
        };
        alpha = back.clamp(0.1 * alpha, 0.5 * alpha);
        if alpha < least {
            break;
        }
    }
    let mut searched = Searched {
        alpha,
        first,
        slope,
        found,
    };
    if newton && higher.is_none() && first < 1.0 {
        farther(members, coupling, &mut searched);
    }
    if let (true, Some(higher)) = (newton, higher) {
        between(members, coupling, &mut searched, higher);
    }
    searched
}

/// Goes on past the contact the first trial stopped at, where it was lower, by fours as long as it
/// gets lower still. A light thing about to land on another all but touches it: every round stopped
/// at a hundredth of its way, though the contact, once closed, hardly pushed (ADR-0135).
fn farther(members: &mut [Member<'_>], coupling: &dyn Coupling, searched: &mut Searched) {
    let Some(mut lowest) = searched.found.take_if(|f| f.forces) else {
        return;
    };
    while searched.alpha < 1.0 {
        crate::profile::add(crate::profile::Slot::Trials, 1);
        let next = (4.0 * searched.alpha).min(1.0);
        let at = trial(members, coupling, next, false);
        lowest.forces = false;
        if at.value >= lowest.value {
            for (s, v) in members.iter_mut() {
                v.work.set_trial(s, searched.alpha);
            }
            break;
        }
        (lowest, searched.alpha) = (at, next);
    }
    searched.first = searched.alpha;
    searched.found = Some(lowest);
}

/// Looks on between where the search found it lower and the shortest way it found `higher`, as long
/// as it gets lower still. A thing sliding to a stop: its friction's force stays as it is until the
/// slip is all but gone and then drops, so the whole step is too far and the minimum is half way,
/// where the first lower place was at a tenth, round after round (ADR-0135).
fn between(
    members: &mut [Member<'_>],
    coupling: &dyn Coupling,
    searched: &mut Searched,
    higher: f64,
) {
    for _ in 0..3 {
        let Some(lowest) = searched.found.as_mut() else {
            return;
        };
        crate::profile::add(crate::profile::Slot::Trials, 1);
        let next = (searched.alpha * higher).sqrt();
        let at = trial(members, coupling, next, false);
        lowest.forces = false;
        if at.value >= lowest.value {
            for (s, v) in members.iter_mut() {
                v.work.set_trial(s, searched.alpha);
            }
            return;
        }
        (*lowest, searched.alpha) = (at, next);
    }
}
