//! Convex-volume subtraction shared by plane/wedge/bore cuts and bark
//! peeling (ADR-0046, audit C3/C4): successive exact half-space splits
//! of one cell against a convex K, with dust-culled pieces told apart
//! from genuinely disjoint ones.

use super::clip::{ConvexCell, FaceSurface, SplitHalf, split_cell};
use creeer_math::glam::DVec3;

pub(super) type Plane = (DVec3, f64);

/// A regular prism has cyclic side planes followed by the two end caps.
/// If sequential splits make dust, try a partition that keeps the backing
/// intact and shares the surrounding material between the walls.
pub(super) fn prism(cell: ConvexCell, planes: &[Plane], surface: FaceSurface) -> Subtraction {
    if is_disjoint(&cell, planes) {
        return subtract_k(cell, planes, surface);
    }
    let mut result = subtract_k(cell.clone(), planes, surface);
    if (result.culled
        || result
            .kept
            .iter()
            .any(|c| c.volume < super::ops::SLIVER_VOL))
        && let Some(parts) = sectors(cell, planes, surface)
    {
        result.kept = parts;
    }
    result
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
    for (i, &(n, d)) in walls.iter().enumerate() {
        // Keep only the region where this wall's signed distance is
        // positive and maximal. For cyclic normals its two neighbours
        // bound that sector. Adjacent sectors share the same bisector.
        let SplitHalf::Cell(mut piece) = split_cell(&cell, n, d, surface).1 else {
            return None;
        };
        for j in [(i + walls.len() - 1) % walls.len(), (i + 1) % walls.len()] {
            let (m, e) = walls[j];
            let scale = (m - n).length();
            let SplitHalf::Cell(c) =
                split_cell(&piece, (m - n) / scale, (e - d) / scale, surface).0
            else {
                return None;
            };
            piece = c;
        }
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
        let (in_half, out_half) = split_cell(&cur, normal, offset, cut_surface);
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

/// Exact separating-plane quick reject: returns true if all vertices of `cell` lie strictly
/// outside (`n · v >= d`) at least one half-space of `K`.
pub(super) fn is_disjoint(cell: &ConvexCell, planes: &[(DVec3, f64)]) -> bool {
    planes
        .iter()
        .any(|&(n, d)| cell.vertices.iter().all(|&v| n.dot(v) >= d - 1e-9))
}
