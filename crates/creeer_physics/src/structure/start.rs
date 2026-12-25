//! Where a step's search for its minimum starts.

use super::group::{Coupling, Member, states};
use creeer_math::glam::{DQuat, DVec3};

/// Whether a structure was struck, and no step solved to its end since.
pub(super) fn struck(members: &[Member<'_>]) -> bool {
    (members.iter()).any(|(s, v)| v.struck && !s.elements.is_empty())
}

/// After a blow, until a step is solved to its end (`ImplicitSolver::struck`), Newton starts where
/// the step's objective is lower: at the prediction, where the members are, or where the step began
/// (`start`). A blow gives one joint its speed as if nothing held it: a bench's, struck at 2.5 m/s,
/// is predicted 4 cm off, torn from everything, where it goes less than a tenth of a millimetre,
/// and from there the search needs hundreds of rounds (ADR-0133). (All other motion keeps its
/// prediction, the nearer start by far.)
pub(super) fn lower(
    members: &mut [Member<'_>],
    coupling: &dyn Coupling,
    start: &[(Vec<DVec3>, Vec<DQuat>)],
) {
    if !struck(members) {
        return;
    }
    let value = |members: &mut [Member<'_>]| {
        let own: f64 = (members.iter_mut())
            .map(|(s, v)| v.work.evaluate(s, false, false).0)
            .sum();
        own + coupling.energy(&states(members))
    };
    let predicted = value(members);
    let mut other = start.to_vec();
    let mut swap = |members: &mut [Member<'_>]| {
        for ((s, _), (x, q)) in members.iter_mut().zip(&mut other) {
            std::mem::swap(&mut s.position, x);
            std::mem::swap(&mut s.orientation, q);
        }
    };
    swap(members);
    if value(members) >= predicted {
        swap(members);
    }
    // What the plastic laws found at the one place is no guess for the other: a sound bench top
    // broke by it, untouched.
    for (_, v) in members.iter_mut() {
        v.work.flow_guess.clear();
    }
}
