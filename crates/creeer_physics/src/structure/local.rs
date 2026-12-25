//! The search for a step's minimum runs near its own origin.
//!
//! On a planet a place is some 10⁵ m from the world's origin, and is known to 6·10⁻¹¹ m. The
//! step's energy then came out by up to 10⁻⁹ J otherwise at one place than a hair beside it, more
//! than the last rounds of the search win: their line searches went back and forth on rounding,
//! up to the most rounds a step may take (ADR-0135). Whole metres are taken from every place the
//! search uses and put back after it, both without any rounding; within a kilometre of the world's
//! origin nothing is taken.

use super::group::{Coupling, Member};
use creeer_math::glam::{DQuat, DVec3};

/// Nearer the world's origin than this (m, along each axis) places are fine as they are.
const NEAR: f64 = 1024.0;

/// The origin for a group's search: whole metres at its first body.
fn origin(members: &[Member<'_>]) -> DVec3 {
    let whole = |x: f64| if x.abs() < NEAR { 0.0 } else { x.round() };
    let at = members[0].0.position[0];
    DVec3::new(whole(at.x), whole(at.y), whole(at.z))
}

/// Moves every place `members` and `coupling` use in the search by `by`, and the `start` it may
/// begin at.
fn shift(
    members: &mut [Member<'_>],
    coupling: &mut dyn Coupling,
    start: &mut [(Vec<DVec3>, Vec<DQuat>)],
    by: DVec3,
) {
    for (s, v) in members.iter_mut() {
        let w = &mut v.work;
        let places = s
            .position
            .iter_mut()
            .chain(&mut w.x_star)
            .chain(&mut w.x_hat);
        for x in places.chain(w.dashpot_ref.iter_mut().map(|(x, _)| x)) {
            *x += by;
        }
        w.origin -= by;
    }
    for x in start.iter_mut().flat_map(|(x, _)| x) {
        *x += by;
    }
    coupling.shift(by);
}

/// `search`, near its own origin.
pub(super) fn near(
    members: &mut [Member<'_>],
    coupling: &mut dyn Coupling,
    start: &mut [(Vec<DVec3>, Vec<DQuat>)],
    search: impl FnOnce(&mut [Member<'_>], &mut dyn Coupling, &[(Vec<DVec3>, Vec<DQuat>)]) -> bool,
) -> bool {
    let origin = origin(members);
    if origin == DVec3::ZERO {
        return search(members, coupling, start);
    }
    shift(members, coupling, start, -origin);
    let found = search(members, coupling, start);
    shift(members, coupling, start, origin);
    found
}
