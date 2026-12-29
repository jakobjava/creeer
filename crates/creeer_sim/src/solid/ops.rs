//! Geometric cutting on [`SolidBody`]: convex subtraction, bark peeling, coalescing.

use super::clip::{ConvexCell, ConvexFace, FaceSurface};
use super::ops_planes::{bore_planes, plane_slab, wedge_planes};
use super::subtract::{Plane, subtract_k};
use super::{MAX_VISUAL_CELLS, RevisionGap, Shape, SolidBody, SolidCut};
use creeer_math::glam::DVec3;

/// Exact mass-conserving accounting returned by [`SolidBody::apply`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CutResult {
    /// Total solid volume removed (m³): exact `volume_before - volume_after`.
    pub removed_volume: f64,
    /// Approximate bark surface area removed or peeled (m²).
    pub bark_removed: f64,
    /// Whether any cell changed.
    pub changed: bool,
}

/// Sliver threshold (m³): after a change, cells under 2 cm³ merge into a
/// convex face-neighbour or leave as dust (rule g; `MIN_CELL_VOL` culls
/// below this; `settle.rs`). Per-material pack data replaces it later.
pub const SLIVER_VOL: f64 = 2e-6;

impl SolidBody {
    /// Applies one change message to this solid's current cells and returns
    /// exact volume accounting. A recipe materialises on the first change.
    /// Nothing is recorded: the cells after the cut are the truth.
    pub fn apply(&mut self, cut: SolidCut) -> CutResult {
        // A sever moves no matter: mark the pair, bump revision like any
        // change (rule e chain stays consecutive), report no removal.
        if let SolidCut::Sever { a, b } = cut {
            self.note_severed(a, b);
            self.revision = self.revision.wrapping_add(1);
            return CutResult {
                removed_volume: 0.0,
                bark_removed: 0.0,
                changed: true,
            };
        }
        let before = self.volume();
        self.materialize();
        let Shape::Cells(rc) = &self.shape else {
            return CutResult::default();
        };
        // Work on an owned copy (the stored slice is a shared `Arc` behind
        // `cells()` cache/clones); assign back once, below.
        let mut work: Vec<ConvexCell> = rc.to_vec();
        let cells = &mut work;
        let (changed, bark_removed) = match &cut {
            SolidCut::Wedge {
                point,
                into,
                edge,
                depth,
                half_angle,
                half_width,
                surface,
            } => {
                let Some((planes, lo, hi)) =
                    wedge_planes(*point, *into, *edge, *depth, *half_angle, *half_width)
                else {
                    return CutResult::default();
                };
                subtract_convex(cells, &planes, Some((lo, hi)), *surface, subtract_k)
            }
            SolidCut::Plane {
                point,
                normal,
                kerf,
                extent,
                surface,
            } => {
                let Some((planes, aabb)) = plane_slab(*point, *normal, *kerf, *extent) else {
                    return CutResult::default();
                };
                subtract_convex(cells, &planes, aabb, *surface, subtract_k)
            }
            SolidCut::Kerf {
                point,
                normal,
                kerf,
                extent,
                surface,
            } => {
                let Some((planes, aabb)) = plane_slab(*point, *normal, *kerf, Some(*extent)) else {
                    return CutResult::default();
                };
                subtract_convex(cells, &planes, aabb, *surface, super::subtract::slab)
            }
            SolidCut::Peel {
                point,
                radius,
                depth,
            } => apply_peel(cells, *point, *radius, *depth),
            SolidCut::Sever { .. } => (false, 0.0), // handled above, pre-clip
            SolidCut::Bore {
                point,
                axis,
                radius,
                depth,
                sides,
                surface,
            } => {
                let Some((planes, lo, hi)) = bore_planes(*point, *axis, *radius, *depth, *sides)
                else {
                    return CutResult::default();
                };
                subtract_convex(
                    cells,
                    &planes,
                    Some((lo, hi)),
                    *surface,
                    super::subtract::prism,
                )
            }
        };
        if !changed {
            return CutResult::default();
        }
        if cells.len() > MAX_VISUAL_CELLS {
            super::shapes::coalesce_cells(cells);
        }
        match cut {
            SolidCut::Kerf { .. } => super::settle::settle_fine(cells, false),
            SolidCut::Bore { .. } => super::settle::settle_fine(cells, true),
            _ => super::settle::settle_slivers(cells, rc),
        }
        // Clipping renumbers cells: severed pairs no longer name faces.
        self.severed.clear();
        let after: f64 = cells.iter().map(|c| c.volume).sum();
        self.shape = Shape::Cells(work.into());
        // Marks on the wood this cut took go with their cells.
        self.prune_marks();
        self.prune_shaved();
        self.revision = self.revision.wrapping_add(1);
        CutResult {
            removed_volume: (before - after).max(0.0),
            bark_removed,
            changed: true,
        }
    }

    /// Applies a change message that must follow revision `expected`
    /// (rule e): the same [`apply`](Self::apply) the server ran, so a
    /// client holding the previous revision ends bit-identical. On a gap
    /// nothing is applied and the caller resyncs from the whole shape.
    pub fn apply_message(
        &mut self,
        expected: u32,
        cut: SolidCut,
    ) -> Result<CutResult, RevisionGap> {
        if self.revision != expected {
            return Err(RevisionGap {
                expected,
                found: self.revision,
            });
        }
        Ok(self.apply(cut))
    }
}

/// Subtracts convex `K = ⋂ {x | n·x <= d}` from intersecting cells: `(changed, bark removed)`.
fn subtract_convex(
    cells: &mut Vec<ConvexCell>,
    planes: &[(DVec3, f64)],
    aabb: Option<(DVec3, DVec3)>,
    cut_surface: FaceSurface,
    subtract: impl Fn(ConvexCell, &[Plane], FaceSurface) -> super::subtract::Subtraction,
) -> (bool, f64) {
    let mut next: Vec<ConvexCell> = Vec::with_capacity(cells.len() + 8);
    let mut changed = false;
    let mut bark_removed = 0.0;
    for cell in std::mem::take(cells) {
        if let Some((lo, hi)) = aabb
            && !cell.overlaps_box(lo, hi, 1e-4)
        {
            next.push(cell);
            continue;
        }
        let sub = subtract(cell, planes, cut_surface);
        if sub.removed.is_some() || sub.culled {
            changed = true;
        }
        if let Some(removed) = &sub.removed {
            for (i, f) in removed.faces.iter().enumerate() {
                if f.surface == FaceSurface::Bark {
                    bark_removed += removed.face_area(i);
                }
            }
        }
        next.extend(sub.kept);
    }
    *cells = next;
    (changed, bark_removed)
}

/// Whether `face` has its middle within `reach` of `point`, taken as far along it as `point` is, or
/// a corner. (By its middle and corners alone, a blow between them on a pole's 1.6 m faces found no
/// bark there: ADR-0152.)
fn face_near(cell: &ConvexCell, face: &ConvexFace, point: DVec3, reach: f64) -> bool {
    let at = |k: usize| cell.vertices[face.ring[k % face.ring.len()]];
    let corners = || (0..face.ring.len()).map(at);
    #[allow(clippy::cast_precision_loss)]
    let middle = corners().sum::<DVec3>() / face.ring.len() as f64;
    // The way it is longest.
    let along = (0..face.ring.len())
        .map(|k| at(k + 1) - at(k))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .map_or(DVec3::ZERO, DVec3::normalize_or_zero);
    let far = |p: DVec3| (p - middle).dot(along);
    let (lo, hi) = corners().fold((0.0_f64, 0.0_f64), |(lo, hi), c| {
        (lo.min(far(c)), hi.max(far(c)))
    });
    let beside = middle + along * far(point).clamp(lo, hi);
    corners()
        .chain([beside])
        .any(|p| p.distance_squared(point) <= reach * reach)
}

/// Shaves `depth` m off front-facing `Bark` faces within `radius` of
/// `point`, only inside the `point ± radius` box (C4): never infinite
/// across a cell, never the far side of a thin plate. Returns
/// `(any_changed, bark_area_removed)`.
fn apply_peel(cells: &mut Vec<ConvexCell>, point: DVec3, radius: f64, depth: f64) -> (bool, f64) {
    if !(radius > 0.0 && depth > 0.0) {
        return (false, 0.0);
    }
    let lo = point - DVec3::splat(radius);
    let hi = point + DVec3::splat(radius);
    let box_planes: Vec<Plane> = vec![
        (DVec3::X, hi.x),
        (DVec3::NEG_X, -lo.x),
        (DVec3::Y, hi.y),
        (DVec3::NEG_Y, -lo.y),
        (DVec3::Z, hi.z),
        (DVec3::NEG_Z, -lo.z),
    ];
    let mut changed = false;
    let mut bark_area = 0.0;
    let mut next = Vec::with_capacity(cells.len());
    for cell in std::mem::take(cells) {
        if !cell.overlaps_box(lo, hi, 1e-4) {
            next.push(cell);
            continue;
        }
        // Front-facing bark faces only: a face pointing away from the
        // centre is the far side of a thin plate, not the grazed surface.
        let targets: Vec<(DVec3, f64)> = cell
            .faces
            .iter()
            .filter(|f| f.surface == FaceSurface::Bark)
            .filter(|f| f.normal.dot(point - cell.centroid) > 0.0)
            .filter(|f| face_near(&cell, f, point, radius))
            .map(|f| (f.normal, f.offset))
            .collect();
        if targets.is_empty() {
            next.push(cell);
            continue;
        }
        let mut pieces = vec![cell];
        for (normal, offset) in targets {
            // K = {x | normal·x >= offset - depth} ∩ box: the local patch.
            let mut planes = vec![(-normal, -(offset - depth))];
            planes.extend_from_slice(&box_planes);
            let mut kept_pieces = Vec::with_capacity(pieces.len() + 2);
            for piece in pieces {
                let sub = subtract_k(piece, &planes, FaceSurface::CutWood);
                if sub.removed.is_some() || sub.culled {
                    changed = true;
                }
                if let Some(removed) = &sub.removed {
                    for (i, f) in removed.faces.iter().enumerate() {
                        if f.surface == FaceSurface::Bark {
                            bark_area += removed.face_area(i);
                        }
                    }
                }
                kept_pieces.extend(sub.kept);
            }
            pieces = kept_pieces;
            if pieces.is_empty() {
                break;
            }
        }
        next.extend(pieces);
    }
    *cells = next;
    (changed, bark_area)
}
