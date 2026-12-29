//! Convex-volume subtraction shared by plane/wedge/bore cuts and bark
//! peeling (ADR-0046, audit C3/C4): successive exact half-space splits
//! of one cell against a convex K, with dust-culled pieces told apart
//! from genuinely disjoint ones.

use super::clip::{ConvexCell, FaceSurface, SplitHalf, split_cell, split_fine};
use creeer_math::glam::DVec3;

pub(super) type Plane = (DVec3, f64);

/// Seams match to so much (m).
const SEAM: f64 = 1e-6;

/// A regular prism has cyclic side planes followed by the two end caps. Bored deeper bite by bite,
/// it leaves what is about it in one piece from face to face, and only its own core below grows
/// shorter (`cored`; ADR-0157: capped first, the wood behind the floor was a plate as wide as the
/// piece, thinner each bite, and went as dust at last). Where that makes dust, successive splits;
/// if they do too, a partition that keeps the backing intact and shares the surrounding material
/// between the walls.
pub(super) fn prism(cell: ConvexCell, planes: &[Plane], surface: FaceSurface) -> Subtraction {
    // (Set in its own hole again it is off by what a place on a planet is rounded to.)
    let beside = |&(n, d): &Plane| cell.vertices.iter().all(|&v| n.dot(v) >= d - SEAM);
    if planes.iter().any(beside) {
        return Subtraction {
            kept: vec![cell],
            removed: None,
            culled: false,
        };
    }
    let mut result = subtract_k(cell.clone(), planes, surface);
    let sliver = |c: &ConvexCell| c.volume < super::ops::SLIVER_VOL;
    if !result.culled && !result.kept.iter().any(sliver) {
        return result;
    }
    if let Some((kept, removed)) = cored(&cell, planes, surface) {
        return Subtraction {
            kept,
            culled: removed.is_none(),
            removed,
        };
    }
    if let Some(parts) = sectors(cell, planes, surface) {
        result.kept = parts;
    }
    result
}

/// `cell` parted into what lies beside the prism, each wall's share as long as the cell is, and
/// what is left of its core beyond the caps; and what the prism takes, if a bite of it is more than
/// dust. None if anything that stays is.
fn cored(
    cell: &ConvexCell,
    planes: &[Plane],
    surface: FaceSurface,
) -> Option<(Vec<ConvexCell>, Option<ConvexCell>)> {
    let (walls, caps) = planes.split_at(planes.len() - 2);
    let mut parts = Vec::with_capacity(planes.len());
    let mut core = cell.clone();
    for i in 0..walls.len() {
        // (A core already there ends at the wall.)
        let (n, d) = walls[i];
        if cell.vertices.iter().all(|&v| n.dot(v) <= d + SEAM) {
            continue;
        }
        match beside(cell, walls, i, surface) {
            SplitHalf::Cell(c) => parts.push(c),
            SplitHalf::Empty => (),
            SplitHalf::Culled => return None,
        }
        core = match split_cell(&core, n, d, surface).0 {
            SplitHalf::Cell(c) => c,
            SplitHalf::Empty | SplitHalf::Culled => return None,
        };
    }
    // (What stands before the mouth first, then what is beyond the floor.)
    for &(n, d) in caps.iter().rev() {
        let (inside, outside) = split_fine(&core, n, d, surface);
        match outside {
            SplitHalf::Empty => (),
            SplitHalf::Cell(c) => parts.push(c),
            SplitHalf::Culled => return None,
        }
        core = match inside {
            SplitHalf::Cell(inner) => inner,
            SplitHalf::Culled => return Some((parts, None)),
            SplitHalf::Empty => return None,
        };
    }
    Some((parts, Some(core)))
}

/// What of `cell` lies beyond wall `i` and farther beyond it than beyond any other. For cyclic
/// normals its two neighbours bound that; adjacent shares have the same bisector.
fn beside(cell: &ConvexCell, walls: &[Plane], i: usize, surface: FaceSurface) -> SplitHalf {
    let (n, d) = walls[i];
    let mut half = split_cell(cell, n, d, surface).1;
    for j in [(i + walls.len() - 1) % walls.len(), (i + 1) % walls.len()] {
        let (m, e) = walls[j];
        let scale = (m - n).length();
        let SplitHalf::Cell(piece) = half else {
            return half;
        };
        half = split_cell(&piece, (m - n) / scale, (e - d) / scale, surface).0;
    }
    half
}

fn sectors(
    mut cell: ConvexCell,
    planes: &[Plane],
    surface: FaceSurface,
) -> Option<Vec<ConvexCell>> {
    let (walls, caps) = planes.split_at(planes.len() - 2);
    let mut parts = Vec::with_capacity(planes.len());
    for &(n, d) in caps {
        let (inside, outside) = split_cell(&cell, n, d, surface);
        let SplitHalf::Cell(inner) = inside else {
            return None;
        };
        cell = inner;
        match outside {
            SplitHalf::Empty => (),
            SplitHalf::Cell(c) => parts.push(c),
            SplitHalf::Culled => return None,
        }
    }
    for i in 0..walls.len() {
        let SplitHalf::Cell(piece) = beside(&cell, walls, i, surface) else {
            return None;
        };
        parts.push(piece);
    }
    parts
        .iter()
        .all(|c| c.volume >= super::ops::SLIVER_VOL)
        .then_some(parts)
}

/// Result of subtracting one convex `K` from one cell.
pub(super) struct Subtraction {
    /// Pieces of the cell outside `K` (the whole cell, unsplit, when disjoint).
    pub(super) kept: Vec<ConvexCell>,
    /// The `K ∩ cell` piece when it survived clipping (dropped by callers).
    pub(super) removed: Option<ConvexCell>,
    /// `K ∩ cell` (or an outside sliver) existed but was culled as dust
    /// below the minimum cell volume: it still left
    /// the solid, so callers must keep `kept` and count the change (C3).
    pub(super) culled: bool,
}

/// Subtracts `K = ⋂ {x | n·x <= d}` from `cell` by successive plane splits,
/// keeping the outside partition. A genuinely empty intersection keeps
/// the cell whole; a dust-culled intersection keeps the outside pieces
/// (the dust leaves as chips, accounted by the caller's volume delta).
pub(super) fn subtract_k(
    cell: ConvexCell,
    planes: &[Plane],
    cut_surface: FaceSurface,
) -> Subtraction {
    subtract_by(split_cell, cell, planes, cut_surface)
}

/// The same, each split by `split`.
fn subtract_by(
    split: impl Fn(&ConvexCell, DVec3, f64, FaceSurface) -> (SplitHalf, SplitHalf),
    cell: ConvexCell,
    planes: &[Plane],
    cut_surface: FaceSurface,
) -> Subtraction {
    if is_disjoint(&cell, planes) {
        return Subtraction {
            kept: vec![cell],
            removed: None,
            culled: false,
        };
    }
    let mut inside = Some(cell.clone());
    let mut outside_parts: Vec<ConvexCell> = Vec::new();
    let mut culled = false;
    let mut disjoint = false;
    for &(normal, offset) in planes {
        let Some(cur) = inside.take() else { break };
        let (in_half, out_half) = split(&cur, normal, offset, cut_surface);
        match out_half {
            SplitHalf::Cell(out) => outside_parts.push(out),
            SplitHalf::Empty => {}
            SplitHalf::Culled => culled = true,
        }
        match in_half {
            SplitHalf::Cell(kept) => inside = Some(kept),
            SplitHalf::Empty => disjoint = true,
            SplitHalf::Culled => culled = true,
        }
        if inside.is_none() {
            break;
        }
    }
    if disjoint {
        // `K ∩ cell` is empty (a narrowing piece fell wholly outside a
        // later plane): keep the cell unsplit, dust slivers included.
        return Subtraction {
            kept: vec![cell],
            removed: None,
            culled: false,
        };
    }
    Subtraction {
        removed: inside,
        kept: outside_parts,
        culled,
    }
}

/// A kerf wall this near one already there is that one (m), or this share of the kerf's width.
const HAIR: f64 = super::bar::HAIR;
const HAIR_SHARE: f64 = 0.15;

/// Subtracts a kerf: `planes` are its two walls, then what bounds it. A blade gone on with a hair
/// beside its own kerf stays in it: the wood beside is not reached, the wood under the kerf is taken
/// as wide as it is. And no strip that is only partly in the kerf is dropped as dust. (Split off
/// along the wall first, it went as long as the cell was, however deep the cut: seams match to a
/// micrometre, so what lay on either side was parted.)
pub(super) fn slab(cell: ConvexCell, planes: &[Plane], surface: FaceSurface) -> Subtraction {
    let (walls, bounds) = planes.split_at(planes.len().min(2));
    let out = |&(n, d): &Plane| cell.vertices.iter().any(|&v| n.dot(v) > d + 1e-9);
    let [(n0, d0), (n1, d1)] = *walls else {
        return subtract_by(split_fine, cell, planes, surface);
    };
    if !bounds.iter().any(out) || is_disjoint(&cell, planes) {
        return subtract_by(split_fine, cell, planes, surface);
    }
    let hair = HAIR.min(HAIR_SHARE * (d0 + d1));
    let mut kept: Vec<Plane> = Vec::with_capacity(planes.len());
    let mut strip = false;
    for (n, d) in [(n0, d0), (n1, d1)] {
        let along = cell.vertices.iter().map(|&v| n.dot(v));
        let (lo, hi) = along.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        if d - lo < hair {
            return Subtraction {
                kept: vec![cell],
                removed: None,
                culled: false,
            };
        }
        if hi - d < hair {
            continue; // (All of it on that side.)
        }
        let small = |half: &SplitHalf| match half {
            // (What is left of it beside or under the cut would go as fuzz.)
            SplitHalf::Cell(c) => super::settle::is_fuzz(c),
            SplitHalf::Culled => true,
            SplitHalf::Empty => false,
        };
        let (within, beyond) = split_fine(&cell, n, d, surface);
        strip |= small(&within) || small(&beyond);
        kept.push((n, d));
    }
    let film = |half: &SplitHalf| match half {
        SplitHalf::Cell(c) => super::settle::is_film(c),
        SplitHalf::Culled => true,
        SplitHalf::Empty => false,
    };
    let mut ends: Vec<Plane> = Vec::with_capacity(bounds.len());
    for &(n, d) in bounds {
        let (within, beyond) = split_fine(&cell, n, d, surface);
        if film(&within) {
            return Subtraction {
                kept: vec![cell],
                removed: None,
                culled: false,
            };
        }
        // (No film is left under it for the wood beside to stand on: a tooth fell off a cog.)
        if !film(&beyond) {
            ends.push((n, d));
        }
    }
    let at = if strip { 0 } else { kept.len() };
    kept.splice(at..at, ends);
    subtract_by(split_fine, cell, &kept, surface)
}

/// Exact separating-plane quick reject: returns true if all vertices of `cell` lie strictly
/// outside (`n · v >= d`) at least one half-space of `K`.
pub(super) fn is_disjoint(cell: &ConvexCell, planes: &[(DVec3, f64)]) -> bool {
    planes
        .iter()
        .any(|&(n, d)| cell.vertices.iter().all(|&v| n.dot(v) >= d - 1e-9))
}
