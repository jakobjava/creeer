//! The first step after a blow: the energy guard's fallback solved beside a draft of the step it is
//! sure to refuse (`group.rs`).

use super::group::{Coupling, Member, substep};
use super::guard::{ENERGY_SLACK, Energies};
use super::solver::Scheme;

/// A draft this many times over the guard's slack is refused.
const SURELY: f64 = 100.0;

/// A step refused by its draft: the draft's energies, and whether the fallback's solve, which the
/// members now are at the end of, got to its own.
pub(super) struct Refused {
    pub energies: Energies,
    pub converged: bool,
}

/// Right after a blow: whether BDF2 gains so much energy (`ended`, from `before`) that the guard is
/// sure to refuse it, and then the substep by its fallback, backward Euler, in its place.
///
/// BDF2 takes the struck joint to have moved at its new speed a step ago
/// (`ImplicitSolver::reset_history`), and where the rest of the structure stops it, throws it back:
/// on a bench by 380 times the guard's slack, every time. A draft shows that within two rounds, to
/// 0.03 mJ of 1.3 J, and the four rounds after them were for nothing. It is made of copies, beside
/// the fallback: that is nearly always wanted (ADR-0135). Which of the two counts hangs on the
/// draft's energy alone, not on which is done first. Not refused, the members are where they were,
/// and the step is solved to its end as any other.
pub(super) fn refused(
    members: &mut [Member<'_>],
    coupling: &mut dyn Coupling,
    scheme: Scheme,
    before: Energies,
    ended: &(impl Fn(&[Member<'_>], &dyn Coupling, Scheme) -> Energies + Sync),
) -> Option<Refused> {
    let mut fresh = false;
    for (s, v) in members.iter_mut() {
        fresh |= std::mem::take(&mut v.fresh) && !s.elements.is_empty();
    }
    if scheme != Scheme::Bdf2 || !fresh {
        return None;
    }
    let mut apart = coupling.copy()?;
    let copied = |(s, v): &mut Member<'_>| {
        // (Every substep begins with no flows built: these are not to be copied.)
        v.work.flows.built.fill(false);
        ((**s).clone(), (**v).clone())
    };
    let mut copies: Vec<_> = members.iter_mut().map(copied).collect();
    let unconverged: Vec<bool> = members.iter().map(|(_, v)| v.unconverged).collect();
    let draft = || {
        let mut copies: Vec<Member<'_>> = copies.iter_mut().map(|(s, v)| (s, v)).collect();
        substep(&mut copies, &mut *apart, scheme, true);
        ended(&copies, &*apart, scheme)
    };
    let fallback = || substep(members, coupling, Scheme::BackwardEuler, false);
    let (energies, converged) = rayon::join(draft, fallback);
    let moving = before.1.max(energies.1) + (energies.2 - before.2).abs();
    if energies.0 > before.0 + SURELY * ENERGY_SLACK * moving {
        // The next step is BDF2's again, and its matrix is made already: the draft's.
        for ((s, v), (_, drafted)) in members.iter_mut().zip(copies) {
            if !s.elements.is_empty() {
                v.take_matrix(drafted);
            }
        }
        return Some(Refused {
            energies,
            converged,
        });
    }
    for ((s, v), was) in members.iter_mut().zip(unconverged) {
        v.restore(s);
        v.unconverged = was;
    }
    None
}
