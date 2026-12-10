//! Geometric cutting operations on [`SolidBody`]: convex-volume subtraction (`Wedge`, `Plane`,
//! `Bore`), local bark peeling (`Peel`), and coplanar cell coalescing.

use super::clip::{ConvexCell, FaceSurface};
use super::subtract::{Plane, subtract_k};
use super::{MAX_VISUAL_CELLS, PlaneExtent, RevisionGap, Shape, SolidBody, SolidCut};
use creeer_math::det;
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

/// Sliver threshold (m³): after a change, cells under 2 cm³ (about a
/// 12.6 mm cube) merge into a convex face-neighbour or leave as dust
/// (rule g). Below `MIN_CELL_VOL` clipping already culls dust; this bound
/// is the visible-shard limit. Per-material pack data replaces it with
/// `MatterLaw` (W3-1). A one-cell solid is exempt: a chip is an object.
pub const SLIVER_VOL: f64 = 2e-6;

impl SolidBody {
    /// Applies one change message to this solid's current cells and returns
    /// exact volume accounting. A recipe materialises on the first change.
    /// Nothing is recorded: the cells after the cut are the truth.
    pub fn apply(&mut self, cut: SolidCut) -> CutResult {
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
                subtract_convex(cells, &planes, Some((lo, hi)), *surface)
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
                subtract_convex(cells, &planes, aabb, *surface)
            }
            SolidCut::Peel {
                point,
                radius,
                depth,
            } => apply_peel(cells, *point, *radius, *depth),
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
                subtract_convex(cells, &planes, Some((lo, hi)), *surface)
            }
        };
        if !changed {
            return CutResult::default();
        }
        if cells.len() > MAX_VISUAL_CELLS {
            super::shapes::coalesce_cells(cells);
        }
        settle_slivers(cells);
        let after: f64 = cells.iter().map(|c| c.volume).sum();
        self.shape = Shape::Cells(work.into());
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

/// Subtracts the convex volume `K = ⋂ { x | n · x <= d }` from every intersecting cell.
/// Returns `(any_changed, bark_area_removed)`.
fn subtract_convex(
    cells: &mut Vec<ConvexCell>,
    planes: &[(DVec3, f64)],
    aabb: Option<(DVec3, DVec3)>,
    cut_surface: FaceSurface,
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
        let sub = subtract_k(cell, planes, cut_surface);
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

/// Shaves `depth` m off the `Bark` faces a peel stroke touches: the
/// front-facing bark faces within `radius` of `point`, and only the
/// material inside the `point ± radius` box (C4). The shave plane is
/// therefore never infinite across a cell, a face on the far side of
/// a thin plate is not a target, and a split that removes only dust
/// keeps the remaining core. Returns `(any_changed, bark_area_removed)`.
fn apply_peel(cells: &mut Vec<ConvexCell>, point: DVec3, radius: f64, depth: f64) -> (bool, f64) {
    if !(radius > 0.0 && depth > 0.0) {
        return (false, 0.0);
    }
    let lo = point - DVec3::splat(radius);
    let hi = point + DVec3::splat(radius);
    let r2 = radius * radius;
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
        // Front-facing bark faces near the point: a face whose outward
        // normal points away from the centre cannot be the surface the
        // tool grazes (the far side of a thin plate, C4).
        let targets: Vec<(DVec3, f64)> = cell
            .faces
            .iter()
            .filter(|f| f.surface == FaceSurface::Bark)
            .filter(|f| f.normal.dot(point - cell.centroid) > 0.0)
            .filter_map(|f| {
                #[allow(clippy::cast_precision_loss)]
                let fc =
                    f.ring.iter().map(|&v| cell.vertices[v]).sum::<DVec3>() / f.ring.len() as f64;
                let near = fc.distance_squared(point) <= r2
                    || f.ring
                        .iter()
                        .any(|&v| cell.vertices[v].distance_squared(point) <= r2);
                near.then_some((f.normal, f.offset))
            })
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

/// Rule (g): cells under [`SLIVER_VOL`] merge into a convex face-neighbour
/// (first in index order, deterministic) or leave as dust. Dropped volume
/// is inside the caller's removed accounting, so mass is conserved.
fn settle_slivers(cells: &mut Vec<ConvexCell>) {
    if cells.len() <= 1 {
        return;
    }
    let mut i = 0;
    while i < cells.len() {
        if cells[i].volume >= SLIVER_VOL {
            i += 1;
            continue;
        }
        let merged = (0..cells.len())
            .find(|&j| j != i && super::shapes::try_merge_convex(&cells[i], &cells[j]).is_some());
        match merged {
            Some(j) => {
                let (a, b) = if i < j { (i, j) } else { (j, i) };
                let combined =
                    super::shapes::try_merge_convex(&cells[a], &cells[b]).expect("just merged");
                cells[a] = combined;
                cells.remove(b);
            }
            None => {
                cells.remove(i);
            }
        }
    }
}

type Aabb = (DVec3, DVec3);

/// Builds the 5 half-space planes and conservative AABB for a V-wedge.
fn wedge_planes(
    point: DVec3,
    into: DVec3,
    edge: DVec3,
    depth: f64,
    half_angle: f64,
    half_width: f64,
) -> Option<(Vec<Plane>, DVec3, DVec3)> {
    let into = into.normalize_or_zero();
    let edge = (edge - into * edge.dot(into)).normalize_or_zero();
    if into == DVec3::ZERO
        || edge == DVec3::ZERO
        || !(depth > 1e-4 && half_angle > 0.02 && half_angle < 1.45 && half_width > 1e-4)
    {
        return None;
    }
    let side = into.cross(edge).normalize();
    let apex = point + into * depth;
    let (sa, ca) = (det::sin(half_angle), det::cos(half_angle));
    let n_up = (side * ca + into * sa).normalize();
    let n_dn = (-side * ca + into * sa).normalize();
    let back_reach = (depth * 1.5).max(0.15);
    let back_pt = point - into * back_reach;
    let planes = vec![
        (n_up, n_up.dot(apex)),
        (n_dn, n_dn.dot(apex)),
        (edge, edge.dot(point) + half_width),
        (-edge, (-edge).dot(point) + half_width),
        (-into, (-into).dot(back_pt)),
    ];
    let mouth_half = (depth + back_reach) * det::tan(half_angle);
    let reach = depth + back_reach + half_width + mouth_half;
    let pad = DVec3::splat(reach);
    Some((planes, point - pad, point + pad))
}

/// Builds the 2 (or 6, if bounded) half-space planes for a planar kerf cut.
/// A bounded patch is the caller's oriented rectangle (M1): `along` is
/// re-orthogonalised against the normal and `across` rebuilt as
/// `normal x along`, so the footprint reaches exactly the planned
/// extents along the blade axes instead of an arbitrarily rotated square.
fn plane_slab(
    point: DVec3,
    normal: DVec3,
    kerf: f64,
    extent: Option<PlaneExtent>,
) -> Option<(Vec<Plane>, Option<Aabb>)> {
    let n = normal.normalize_or_zero();
    if n == DVec3::ZERO || !kerf.is_finite() {
        return None;
    }
    // Kerf floor 2 um total: above the severance touch tolerance (1 um,
    // section.rs) and the split epsilon, below any real blade (M3).
    let h = (kerf * 0.5).max(1e-6);
    let d0 = n.dot(point);
    let mut planes = vec![(n, d0 + h), (-n, -d0 + h)];
    let aabb = if let Some(e) = extent {
        if !(e.half_along.is_finite() && e.half_across.is_finite())
            || e.half_along <= 1e-4
            || e.half_across <= 1e-4
        {
            return None;
        }
        let along = (e.along - n * e.along.dot(n)).normalize_or_zero();
        if along == DVec3::ZERO {
            return None;
        }
        let across = n.cross(along);
        for (dir, half) in [
            (along, e.half_along),
            (-along, e.half_along),
            (across, e.half_across),
            (-across, e.half_across),
        ] {
            planes.push((dir, dir.dot(e.center) + half));
        }
        // Exact AABB of the rotated rectangle (plus slab half-thickness).
        let ext = along.abs() * e.half_along + across.abs() * e.half_across;
        let pad = ext + DVec3::splat(h + 0.05);
        Some((e.center - pad, e.center + pad))
    } else {
        None
    };
    Some((planes, aabb))
}

/// Builds `(sides + 2)` half-space planes and AABB for an N-sided cylindrical bore prism.
/// The prism is **inscribed** in the bit circle: flats sit at the apothem
/// `radius cos(pi/n)` and corners exactly on `radius`, so no corner cuts
/// past the bit the energy budget paid for (M1). The removed section is
/// the inscribed polygon, `(n/2) r^2 sin(2 pi/n)` — 90% of `pi r^2` at
/// 8 sides, 97.5% at 16 — never more.
fn bore_planes(
    point: DVec3,
    axis: DVec3,
    radius: f64,
    depth: f64,
    sides: u8,
) -> Option<(Vec<Plane>, DVec3, DVec3)> {
    let ax = axis.normalize_or_zero();
    if ax == DVec3::ZERO || !(radius > 1e-4 && depth > 1e-4) {
        return None;
    }
    let n = usize::from(sides.clamp(3, 32));
    #[allow(clippy::cast_precision_loss)]
    let apothem = radius * det::cos(std::f64::consts::PI / n as f64);
    let u = ax.any_orthonormal_vector();
    let v = ax.cross(u);
    let mut planes = Vec::with_capacity(n + 2);
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let theta = std::f64::consts::TAU * (k as f64) / (n as f64);
        let dir = u * det::cos(theta) + v * det::sin(theta);
        planes.push((dir, dir.dot(point) + apothem));
    }
    planes.push((ax, ax.dot(point + ax * depth)));
    planes.push((-ax, (-ax).dot(point - ax * 0.05)));
    let end = point + ax * depth;
    let pad = DVec3::splat(radius + 0.06);
    Some((planes, point.min(end) - pad, point.max(end) + pad))
}
