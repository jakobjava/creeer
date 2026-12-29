//! The energy the guard compares before and after a step (`group.rs`).

use super::group::{Coupling, Member, states};

/// A group's energy: whole, in motion, and held under weight (J; [`group_energy`]).
pub(super) type Energies = (f64, f64, f64);

/// Energy may rise by this fraction of the energy in motion before the guard rejects a step
/// (rounding, Newmark's bounded energy oscillation, and its second-order error in fields that
/// vary in space): the kinetic and elastic energy before or after the step, whichever is
/// larger, but of the contacts' and struts' energy (found or set anew each step) only what it
/// changed by in the step (`step_group_with`).
pub(super) const ENERGY_SLACK: f64 = 1.0e-3;

/// Total energy (kinetic, elastic, potential of gravity and loads, coupling), its kinetic +
/// elastic part less the coupling's energy held under weight (`Coupling::elastic_and_held`),
/// and that. Member elastic energies come
/// from the last minimisation when it has `just_minimised` the members, or when the state
/// is unchanged since (checked bit for bit). Right after a minimisation only its value is right: the step's plastic flow is not
/// yet permanent, and the members' own elastic energy would count it as stored.
pub(super) fn group_energy(
    members: &[Member<'_>],
    coupling: &dyn Coupling,
    just_minimised: bool,
) -> Energies {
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
