//! What a group's contacts add to an impact's energy books (`stepping.rs`): the rebound may
//! not lift the group's energy above what it had before the step, so whatever is counted
//! after the step and was there before it has to be counted before it too.

use super::Body;
use super::contact::Contacts;
use crate::structure::group::{Coupling, MemberState};

/// Where a group's bodies are.
fn states<'a>(bodies: &'a [&mut Body]) -> Vec<MemberState<'a>> {
    bodies
        .iter()
        .map(|b| MemberState {
            position: &b.structure.position,
            orientation: &b.structure.orientation,
        })
        .collect()
}

/// The elastic energy (J) a group's contacts truly hold at an impact step's start, `left` in
/// them by the last step (if known). Neither a surplus found anew nor what is owed between
/// bodies put there pressed in (`Contacts::owed_energy`) counts: it never existed.
pub(super) fn held_before(bodies: &[&mut Body], contacts: &mut Contacts, left: Option<f64>) -> f64 {
    let states = states(bodies);
    let found = contacts.found_energy(&states) - contacts.owed_energy(&states);
    found.min(left.unwrap_or(f64::INFINITY)).max(0.0)
}

/// What a group's contacts still hold after a step of the energy they owe (J): counted with
/// the rest of the energy after, but none of it came from the group's motion.
pub(super) fn owed_after(bodies: &[&mut Body], contacts: &mut Contacts) -> f64 {
    contacts.owed_energy(&states(bodies))
}
