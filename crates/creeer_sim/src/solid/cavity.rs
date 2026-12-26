//! Cavity subtraction (G3.2 S5, ADR-0056 addendum): a pattern's convex
//! cells subtracted from a host solid, so the hole the pattern occupied
//! is the mould cavity. This is the same `subtract_k` half-space
//! machinery every cut in `ops.rs` uses (ADR-0046) — pressing a pattern
//! into wet clay is one more convex subtraction, never a mould mode.
//!
//! Coordinates: pattern cells are in the **host's body-local frame**.
//! Placing the pattern (its pose against the host) is the caller's data
//! (v1: the pattern solid is placed intersecting the clay solid; the
//! hand-pressing carry contacts that will do this in play are S2's
//! wiring, recorded in the ADR's Limits). The operation itself is
//! pose-free: it only sees cells.

use super::clip::{ConvexCell, FaceSurface};
use super::subtract::subtract_k;
use super::{MAX_VISUAL_CELLS, Shape, SolidBody};
use creeer_math::glam::DVec3;

impl SolidBody {
    /// Subtracts every pattern cell (in this solid's body-local frame)
    /// from this solid, returning the holed host and the **removed mass**
    /// (kg): the host's own density times the volume that left
    /// (`volume_before - volume_after`), dust-culled slivers included
    /// (`subtract_k` books a culled piece as removed, and
    /// `settle_slivers` drops its dust into the same volume delta — the
    /// one accounting `apply` uses, so LAWS 3 closes in the caller, who
    /// books the removed clay as loose bulk of the same mass).
    ///
    /// An untouched host that no pattern cell touches comes back
    /// bit-identical (same shape, same revision) with zero removed. A
    /// changed host materialises to cells, clears its severed pairs and
    /// bumps its revision by one, exactly as a cut does. The subtraction
    /// is O(host cells × pattern cells), once per cavity — never a
    /// per-tick path.
    pub fn subtract_cells(
        &self,
        pattern: &[ConvexCell],
        cut_surface: FaceSurface,
    ) -> (SolidBody, f64) {
        if pattern.is_empty() {
            return (self.clone(), 0.0);
        }
        let before = self.volume();
        let mut host = self.clone();
        host.materialize();
        let Shape::Cells(rc) = &host.shape else {
            return (self.clone(), 0.0);
        };
        let mut cells: Vec<ConvexCell> = rc.to_vec();
        let mut changed = false;
        for tool in pattern {
            // K = the pattern cell itself: the intersection of its face
            // half-spaces `normal · x <= offset` (faces stored outward).
            let planes: Vec<(DVec3, f64)> =
                tool.faces.iter().map(|f| (f.normal, f.offset)).collect();
            let mut next: Vec<ConvexCell> = Vec::with_capacity(cells.len() + 4);
            for cell in cells {
                if !cell.overlaps_box(tool.bounds.0, tool.bounds.1, 1e-4) {
                    next.push(cell);
                    continue;
                }
                let sub = subtract_k(cell, &planes, cut_surface);
                if sub.removed.is_some() || sub.culled {
                    changed = true;
                }
                next.extend(sub.kept);
            }
            cells = next;
            if cells.is_empty() {
                break;
            }
        }
        if !changed {
            return (self.clone(), 0.0);
        }
        if cells.len() > MAX_VISUAL_CELLS {
            super::shapes::coalesce_cells(&mut cells);
        }
        super::settle::settle_slivers(&mut cells, rc);
        let after: f64 = cells.iter().map(|c| c.volume).sum();
        host.shape = Shape::Cells(cells.into());
        host.severed.clear();
        host.revision = host.revision.wrapping_add(1);
        let removed_mass = self.density * (before - after).max(0.0);
        (host, removed_mass)
    }
}

/// Whether the cavity `pattern` would cut in `host` reaches the host's
/// surface (G3.2 S5 gas lock, v1 geometry proxy): a pattern with any
/// vertex not strictly inside the host solid (outside every host cell,
/// or on a cell face within 1e-9 m of its plane, taken before the
/// subtraction) reaches the surface — a sprue or vent hole cut by hand,
/// flush caps included — so the cavity is open and air can leave ahead
/// of the metal front. A pattern wholly inside the host cuts a fully
/// enclosed cavity: sealed.
///
/// Meaningful when the pattern intersects the host. The test is
/// vertex-based (a convex pattern against a possibly compound host):
/// an edge could in principle exit and re-enter between vertices, and
/// a vertex exactly on an internal shared face reads open (the
/// false-open errs vented), which this v1 proxy does not refine —
/// recorded in the ADR's Limits until S2 needs a fuller containment
/// test.
pub fn cavity_is_open(host: &SolidBody, pattern: &[ConvexCell]) -> bool {
    let cells = host.cells();
    pattern
        .iter()
        .flat_map(|tool| tool.vertices.iter())
        .any(|&point| {
            !cells.iter().any(|cell| {
                cell.faces
                    .iter()
                    .all(|face| face.normal.dot(point) < face.offset - 1e-9)
            })
        })
}
