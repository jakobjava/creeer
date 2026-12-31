//! Memoised exact local measures of compound pieces (rooting tick budget): the
//! per-(piece, revision) cache `compound_mass` and the compound cache rebuild read.

use super::*;

/// Piece `pid`'s exact local measures as `mass_properties` returns them, memoised
/// by (piece id, revision) in [`Solids::piece_measures`]: the first read derives
/// them, a revision bump misses and replaces the entry, so repeated compound
/// rebuilds (a rooted crown's per-scan restands) do not re-derive every piece.
pub(in crate::world) fn piece_measures_of(solids: &mut Solids, pid: EntityId) {
    let rev = match solids.bodies.get(&pid) {
        Some(s) => s.revision,
        None => return,
    };
    if solids
        .piece_measures
        .get(&pid)
        .is_some_and(|&(r, _)| r == rev)
    {
        return;
    }
    let m = {
        let s = solids.bodies.get(&pid).expect("just read");
        s.mass_properties()
    };
    solids.piece_measures.insert(pid, (rev, m));
}

/// The memoised measures of piece `pid` at `solid`'s revision, if some rebuild
/// already derived them ([`piece_measures_of`]); `None` before the first read.
pub(in crate::world) fn piece_measures_cached(
    solids: &Solids,
    pid: EntityId,
    solid: &SolidBody,
) -> Option<(f64, DVec3, creeer_math::glam::DMat3)> {
    solids.piece_measures.get(&pid).and_then(
        |&(rev, m)| {
            if rev == solid.revision { Some(m) } else { None }
        },
    )
}
