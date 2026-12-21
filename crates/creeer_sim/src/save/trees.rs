//! The `TREE` section (version 11, G1.7): what was done to the trees (`crate::trees`): cuts into
//! standing trees, the trees down and the height they were cut at, the bodies that are down
//! trees' parts (by their entity ids) and which of them are still on their hinge, how many of
//! the world's fixed shapes are trunks, and the cuts and node_counters in progress on parts. Without it
//! (an earlier version), every tree stands whole.

use super::SaveError;
use crate::trees::{Cut, Part};
use creeer_math::codec::{DecodeError, Reader, Writer};
use creeer_math::glam::{DQuat, DVec3};

/// The trees of a world, as a save keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedTrees {
    pub cuts: Vec<(u64, Cut)>,
    pub down: Vec<(u64, f64)>,
    pub parts: Vec<(u32, Part)>,
    pub hinged: Vec<u32>,
    pub trunks: u64,
    pub cut_counters: Vec<(u32, Cut)>,
    /// A part's node being limbed, and the wood taken out of its branches so far (m³).
    pub node_counters: Vec<(u32, u64, f64)>,
    /// The cells whose trees are made (their keys: the trees are made again from them), those
    /// waiting, and how many of the terrain's edits they have seen.
    pub cells: Vec<u64>,
    pub pending: Vec<u64>,
    pub edits: u64,
    /// Node bonds of born-solid crowns (version 24, trailing): (stem entity, branch entity,
    /// foliage kg, stem-local anchor m, branch-local anchor m, break stress Pa, base radius m).
    /// Absent in older saves (no bonded crowns existed then).
    pub bonds: Vec<(u32, u32, f64, DVec3, DVec3, f64, f64)>,
    /// Branch solids' foliage seeds (version 24, after the bonds): (entity, tree seed).
    /// Absent in saves written before this record existed (bare crowns then).
    pub foliage: Vec<(u32, u64)>,
    /// Compound piece poses (version 25, after the foliage): each non-root
    /// piece of a bonded crown as (piece solid id, root solid id, its origin
    /// in the root piece's frame (m), its turn from its own frame). Absent in
    /// version 24 saves, whose pieces were separate bodies (the server
    /// derives their poses from those bodies at load).
    pub pieces: Vec<(u32, u32, DVec3, DQuat)>,
    /// Hinge pivots of stems still on their hinge (version 25, after the
    /// pieces): (entity, pivot in the root piece's frame (m), across axis).
    /// Absent before (a loaded stem could re-hinge only approximately).
    pub hinge_pivots: Vec<(u32, DVec3, DVec3)>,
    /// Stem pieces' tags (version 25, after the pivots): (stem solid id, the
    /// tree it fell from). Before, loaded stems lost their tag (and with it
    /// `tree_parts`).
    pub stems: Vec<(u32, u64)>,
    /// Hinge wood strengths (version 25, after the stems): (entity, remaining
    /// section area m2, section modulus m3, break stress Pa).
    pub hinge_strengths: Vec<(u32, f64, f64, f64)>,
    /// Rooted standing trees (version 38, trailing): (tree id, rooted compound
    /// root entity, last notch height m up the stem (0/negative: untouched
    /// blows none), root anchor in the root piece frame (m)). The root's pieces
    /// ride `SOLI` bodies and the `TREE` bonds/pieces above like any compound;
    /// untouched rooted trees are not kept (their recipe regrows them). Absent
    /// in older saves: their `SOLI` standing specs migrate at load instead.
    pub roots: Vec<(u64, u32, f64, DVec3)>,
}

impl SavedTrees {
    /// Whether there is nothing to keep. Every field must appear here
    /// (`cuts`, `down`, `parts`, `hinged`, `trunks`, `cut_counters`,
    /// `node_counters`, `cells`, `pending`, `edits`, `bonds`, `foliage`,
    /// `pieces`, `hinge_pivots`, `stems`, `hinge_strengths`): `Save::to_bytes`
    /// writes the `TREE` section iff this is false, so a field left out is
    /// silently dropped when it is the only thing set (audit save-net m3).
    /// A new field joins this predicate in the same commit (ADR-00XX).
    pub fn is_empty(&self) -> bool {
        self.cuts.is_empty()
            && self.down.is_empty()
            && self.parts.is_empty()
            && self.hinged.is_empty()
            && self.trunks == 0
            && self.cut_counters.is_empty()
            && self.node_counters.is_empty()
            && self.cells.is_empty()
            && self.pending.is_empty()
            && self.edits == 0
            && self.bonds.is_empty()
            && self.foliage.is_empty()
            && self.pieces.is_empty()
            && self.hinge_pivots.is_empty()
            && self.stems.is_empty()
            && self.hinge_strengths.is_empty()
            && self.roots.is_empty()
    }
}

fn put_cut(w: &mut Writer, cut: &Cut) {
    w.f64(cut.z);
    w.varint(cut.notches.len() as u64);
    for (side, volume) in &cut.notches {
        w.f64(*side);
        w.f64(*volume);
    }
}

fn get_cut(r: &mut Reader<'_>) -> Result<Cut, DecodeError> {
    let z = r.finite()?;
    let notches = (0..r.count(16)?)
        .map(|_| Ok((r.finite()?, r.finite()?)))
        .collect::<Result<_, DecodeError>>()?;
    Ok(Cut { z, notches })
}

/// The trees as the section holds them.
pub(super) fn trees_bytes(t: &SavedTrees) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(t.cuts.len() as u64);
    for (id, cut) in &t.cuts {
        w.u64(*id);
        put_cut(&mut w, cut);
    }
    w.varint(t.down.len() as u64);
    for (id, z) in &t.down {
        w.u64(*id);
        w.f64(*z);
    }
    w.varint(t.parts.len() as u64);
    for (id, p) in &t.parts {
        w.u32(*id);
        w.u16(p.species);
        w.u64(p.seed);
        for v in [p.dbh, p.from, p.to] {
            w.f64(v);
        }
        w.bytes_with_length(&p.cut);
    }
    w.varint(t.hinged.len() as u64);
    for id in &t.hinged {
        w.u32(*id);
    }
    w.u64(t.trunks);
    w.varint(t.cut_counters.len() as u64);
    for (id, cut) in &t.cut_counters {
        w.u32(*id);
        put_cut(&mut w, cut);
    }
    w.varint(t.node_counters.len() as u64);
    for (id, node, volume) in &t.node_counters {
        w.u32(*id);
        w.u64(*node);
        w.f64(*volume);
    }
    for keys in [&t.cells, &t.pending] {
        w.varint(keys.len() as u64);
        for k in keys {
            w.u64(*k);
        }
    }
    w.u64(t.edits);
    // Node-bond records (version 24, trailing; older saves end at `edits`).
    w.varint(t.bonds.len() as u64);
    for (stem, branch, foliage, stem_at, branch_at, break_stress, base_radius) in &t.bonds {
        w.u32(*stem);
        w.u32(*branch);
        w.f64(*foliage);
        for v in [
            stem_at.x,
            stem_at.y,
            stem_at.z,
            branch_at.x,
            branch_at.y,
            branch_at.z,
        ] {
            w.f64(v);
        }
        w.f64(*break_stress);
        w.f64(*base_radius);
    }
    // Foliage seed records (version 24, after the bonds).
    w.varint(t.foliage.len() as u64);
    for (id, seed) in &t.foliage {
        w.u32(*id);
        w.u64(*seed);
    }
    // Compound piece poses (version 25, after the foliage).
    w.varint(t.pieces.len() as u64);
    for (pid, root, pos, turn) in &t.pieces {
        w.u32(*pid);
        w.u32(*root);
        for v in [pos.x, pos.y, pos.z, turn.x, turn.y, turn.z, turn.w] {
            w.f64(v);
        }
    }
    // Hinge pivots (version 25, after the pieces).
    w.varint(t.hinge_pivots.len() as u64);
    for (id, pivot, across) in &t.hinge_pivots {
        w.u32(*id);
        for v in [pivot.x, pivot.y, pivot.z, across.x, across.y, across.z] {
            w.f64(v);
        }
    }
    // Stem tags (version 25, after the pivots).
    w.varint(t.stems.len() as u64);
    for (id, tree) in &t.stems {
        w.u32(*id);
        w.u64(*tree);
    }
    // Hinge strengths (version 25, after the stems).
    w.varint(t.hinge_strengths.len() as u64);
    for (id, area, wmod, sig) in &t.hinge_strengths {
        w.u32(*id);
        for v in [area, wmod, sig] {
            w.f64(*v);
        }
    }
    // Rooted standing trees (version 38, trailing).
    w.varint(t.roots.len() as u64);
    for (tree, root, notch_z, anchor) in &t.roots {
        w.u64(*tree);
        w.u32(*root);
        w.f64(*notch_z);
        for v in [anchor.x, anchor.y, anchor.z] {
            w.f64(v);
        }
    }
    w.finish()
}

/// The trees from the section's bytes.
pub(super) fn trees_from(bytes: &[u8]) -> Result<SavedTrees, SaveError> {
    let mut r = Reader::new(bytes);
    let cuts = (0..r.count(9)?)
        .map(|_| Ok((r.u64()?, get_cut(&mut r)?)))
        .collect::<Result<_, DecodeError>>()?;
    let down = (0..r.count(16)?)
        .map(|_| Ok((r.u64()?, r.finite()?)))
        .collect::<Result<_, DecodeError>>()?;
    let parts = (0..r.count(38)?)
        .map(|_| {
            let id = r.u32()?;
            Ok((
                id,
                Part {
                    species: r.u16()?,
                    seed: r.u64()?,
                    dbh: r.finite()?,
                    from: r.finite()?,
                    to: r.finite()?,
                    cut: r.bytes_with_length()?.to_vec(),
                },
            ))
        })
        .collect::<Result<_, DecodeError>>()?;
    let hinged = (0..r.count(4)?)
        .map(|_| r.u32())
        .collect::<Result<_, _>>()?;
    let trunks = r.u64()?;
    let cut_counters = (0..r.count(13)?)
        .map(|_| Ok((r.u32()?, get_cut(&mut r)?)))
        .collect::<Result<_, DecodeError>>()?;
    let node_counters = (0..r.count(20)?)
        .map(|_| Ok((r.u32()?, r.u64()?, r.finite()?)))
        .collect::<Result<_, DecodeError>>()?;
    let cells = (0..r.count(8)?)
        .map(|_| r.u64())
        .collect::<Result<_, _>>()?;
    let pending = (0..r.count(8)?)
        .map(|_| r.u64())
        .collect::<Result<_, _>>()?;
    let edits = r.u64()?;
    // Node-bond records (version 24): present only when bytes remain (older saves end here).
    let bonds = if r.remaining() > 0 {
        (0..r.count(9)?)
            .map(|_| {
                let stem = r.u32()?;
                let branch = r.u32()?;
                let foliage = r.finite()?;
                let at = |r: &mut Reader<'_>| -> Result<DVec3, DecodeError> {
                    Ok(DVec3::new(r.finite()?, r.finite()?, r.finite()?))
                };
                let stem_at = at(&mut r)?;
                let branch_at = at(&mut r)?;
                Ok((
                    stem,
                    branch,
                    foliage,
                    stem_at,
                    branch_at,
                    r.finite()?,
                    r.finite()?,
                ))
            })
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    // Foliage seed records (version 24): present only when bytes remain after the bonds.
    let foliage = if r.remaining() > 0 {
        (0..r.count(12)?)
            .map(|_| Ok((r.u32()?, r.u64()?)))
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    // Compound piece poses (version 25): present only when bytes remain.
    let pieces = if r.remaining() > 0 {
        (0..r.count(25)?)
            .map(|_| {
                let pid = r.u32()?;
                let root = r.u32()?;
                let v = |r: &mut Reader<'_>| -> Result<f64, DecodeError> { r.finite() };
                Ok((
                    pid,
                    root,
                    DVec3::new(v(&mut r)?, v(&mut r)?, v(&mut r)?),
                    DQuat::from_xyzw(v(&mut r)?, v(&mut r)?, v(&mut r)?, v(&mut r)?),
                ))
            })
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    // Hinge pivots (version 25): present only when bytes remain after the pieces.
    let hinge_pivots = if r.remaining() > 0 {
        (0..r.count(13)?)
            .map(|_| {
                let id = r.u32()?;
                let at = |r: &mut Reader<'_>| -> Result<DVec3, DecodeError> {
                    Ok(DVec3::new(r.finite()?, r.finite()?, r.finite()?))
                };
                Ok((id, at(&mut r)?, at(&mut r)?))
            })
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    // Stem tags (version 25): present only when bytes remain after the pivots.
    let stems = if r.remaining() > 0 {
        (0..r.count(12)?)
            .map(|_| Ok((r.u32()?, r.u64()?)))
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    // Hinge strengths (version 25): present only when bytes remain.
    let hinge_strengths = if r.remaining() > 0 {
        (0..r.count(28)?)
            .map(|_| Ok((r.u32()?, r.finite()?, r.finite()?, r.finite()?)))
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    // Rooted trees (version 38): present only when bytes remain.
    let roots = if r.remaining() > 0 {
        (0..r.count(9)?)
            .map(|_| {
                Ok((
                    r.u64()?,
                    r.u32()?,
                    r.finite()?,
                    DVec3::new(r.finite()?, r.finite()?, r.finite()?),
                ))
            })
            .collect::<Result<_, DecodeError>>()?
    } else {
        Vec::new()
    };
    r.end()?;
    Ok(SavedTrees {
        cuts,
        down,
        parts,
        hinged,
        trunks,
        cut_counters,
        node_counters,
        cells,
        pending,
        edits,
        bonds,
        foliage,
        pieces,
        hinge_pivots,
        stems,
        hinge_strengths,
        roots,
    })
}

#[cfg(test)]
#[path = "trees_tests.rs"]
mod tests;
