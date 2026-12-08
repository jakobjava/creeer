//! Geometric cutting operations on [`SolidBody`]: convex-volume subtraction (`Wedge`, `Plane`,
//! `Bore`), local bark peeling (`Peel`), and coplanar cell coalescing.

use super::clip::{ConvexCell, FaceSurface, split_cell};
use super::{MAX_VISUAL_CELLS, SolidBody, SolidCut};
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

impl SolidBody {
    /// Applies `cut` to this solid, records it in `self.cuts` if anything changed, and returns
    /// exact volume accounting.
    pub fn apply(&mut self, cut: SolidCut) -> CutResult {
        let before = self.volume();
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
                self.subtract_convex(&planes, Some((lo, hi)), *surface)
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
                self.subtract_convex(&planes, aabb, *surface)
            }
            SolidCut::Peel {
                point,
                radius,
                depth,
            } => self.apply_peel(*point, *radius, *depth),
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
                self.subtract_convex(&planes, Some((lo, hi)), *surface)
            }
            SolidCut::KeepComponent { point } => {
                let comps = self.connected_components_raw();
                if comps.len() <= 1 {
                    return CutResult::default();
                }
                let best = comps
                    .into_iter()
                    .min_by(|a, b| {
                        let da = a
                            .iter()
                            .map(|c| c.centroid.distance_squared(*point))
                            .fold(f64::INFINITY, f64::min);
                        let db = b
                            .iter()
                            .map(|c| c.centroid.distance_squared(*point))
                            .fold(f64::INFINITY, f64::min);
                        da.total_cmp(&db)
                    })
                    .unwrap_or_default();
                self.cells = best;
                (true, 0.0)
            }
            SolidCut::Translate { delta } => {
                if delta.length_squared() < 1e-24 {
                    return CutResult::default();
                }
                for c in &mut self.cells {
                    for v in &mut c.vertices {
                        *v += *delta;
                    }
                    for f in &mut c.faces {
                        f.offset += f.normal.dot(*delta);
                    }
                    c.centroid += *delta;
                    c.bounds = (c.bounds.0 + *delta, c.bounds.1 + *delta);
                }
                (true, 0.0)
            }
        };
        if !changed {
            return CutResult::default();
        }
        if self.cells.len() > MAX_VISUAL_CELLS {
            super::shapes::coalesce_cells(&mut self.cells);
        }
        self.cuts.push(cut);
        self.revision = self.revision.wrapping_add(1);
        let after = self.volume();
        CutResult {
            removed_volume: (before - after).max(0.0),
            bark_removed,
            changed: true,
        }
    }

    /// Subtracts the convex volume `K = ⋂ { x | n · x <= d }` from every intersecting cell.
    /// Returns `(any_changed, bark_area_removed)`.
    fn subtract_convex(
        &mut self,
        planes: &[(DVec3, f64)],
        aabb: Option<(DVec3, DVec3)>,
        cut_surface: FaceSurface,
    ) -> (bool, f64) {
        let mut next: Vec<ConvexCell> = Vec::with_capacity(self.cells.len() + 8);
        let mut changed = false;
        let mut bark_removed = 0.0;

        for cell in self.cells.drain(..) {
            if let Some((lo, hi)) = aabb
                && !cell.overlaps_box(lo, hi, 1e-4)
            {
                next.push(cell);
                continue;
            }
            if is_disjoint(&cell, planes) {
                next.push(cell);
                continue;
            }
            let mut inside = Some(cell.clone());
            let mut outside_parts: Vec<ConvexCell> = Vec::new();
            for &(normal, offset) in planes {
                let Some(cur) = inside.take() else { break };
                let (in_half, out_half) = split_cell(&cur, normal, offset, cut_surface);
                if let Some(out) = out_half {
                    outside_parts.push(out);
                }
                inside = in_half;
            }
            if let Some(removed) = inside {
                changed = true;
                for (i, f) in removed.faces.iter().enumerate() {
                    if f.surface == FaceSurface::Bark {
                        bark_removed += removed.face_area(i);
                    }
                }
                next.extend(outside_parts);
            } else {
                // Cell did not intersect K at all: keep unsplit!
                next.push(cell);
            }
        }
        self.cells = next;
        (changed, bark_removed)
    }

    /// Shaves `depth` m off every `Bark` face within `radius` of `point`, converting it to
    /// `FaceSurface::CutWood`.
    fn apply_peel(&mut self, point: DVec3, radius: f64, depth: f64) -> (bool, f64) {
        if !(radius > 0.0 && depth > 0.0) {
            return (false, 0.0);
        }
        let r_vec = DVec3::splat(radius);
        let r2 = radius * radius;
        let mut changed = false;
        let mut bark_area = 0.0;
        let mut next = Vec::with_capacity(self.cells.len());

        for mut cell in self.cells.drain(..) {
            if !cell.overlaps_box(point - r_vec, point + r_vec, 1e-4) {
                next.push(cell);
                continue;
            }
            let targets: Vec<(DVec3, f64, f64)> = cell
                .faces
                .iter()
                .enumerate()
                .filter(|(_, f)| f.surface == FaceSurface::Bark)
                .filter_map(|(i, f)| {
                    #[allow(clippy::cast_precision_loss)]
                    let fc = f.ring.iter().map(|&v| cell.vertices[v]).sum::<DVec3>()
                        / f.ring.len() as f64;
                    let near = fc.distance_squared(point) <= r2
                        || f.ring
                            .iter()
                            .any(|&v| cell.vertices[v].distance_squared(point) <= r2);
                    near.then(|| (f.normal, f.offset, cell.face_area(i)))
                })
                .collect();
            if targets.is_empty() {
                next.push(cell);
                continue;
            }
            let mut survived = true;
            for (normal, offset, area) in targets {
                if let (Some(kept), Some(_)) =
                    split_cell(&cell, normal, offset - depth, FaceSurface::CutWood)
                {
                    cell = kept;
                    changed = true;
                    bark_area += area;
                } else {
                    // Thin cell peeled completely through; drop it.
                    changed = true;
                    bark_area += area;
                    survived = false;
                    break;
                }
            }
            if survived {
                next.push(cell);
            }
        }
        self.cells = next;
        (changed, bark_area)
    }
}

/// Exact separating-plane quick reject: returns true if all vertices of `cell` lie strictly
/// outside (`n · v >= d`) at least one half-space of `K`.
fn is_disjoint(cell: &ConvexCell, planes: &[(DVec3, f64)]) -> bool {
    planes
        .iter()
        .any(|&(n, d)| cell.vertices.iter().all(|&v| n.dot(v) >= d - 1e-9))
}

type Plane = (DVec3, f64);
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
fn plane_slab(
    point: DVec3,
    normal: DVec3,
    kerf: f64,
    extent: Option<(DVec3, f64)>,
) -> Option<(Vec<Plane>, Option<Aabb>)> {
    let n = normal.normalize_or_zero();
    if n == DVec3::ZERO || !kerf.is_finite() {
        return None;
    }
    let h = (kerf * 0.5).max(1e-4);
    let d0 = n.dot(point);
    let mut planes = vec![(n, d0 + h), (-n, -d0 + h)];
    let aabb = if let Some((center, radius)) = extent {
        if !radius.is_finite() || radius <= 1e-4 {
            return None;
        }
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        planes.push((u, u.dot(center) + radius));
        planes.push((-u, (-u).dot(center) + radius));
        planes.push((v, v.dot(center) + radius));
        planes.push((-v, (-v).dot(center) + radius));
        let pad = DVec3::splat(radius + h + 0.05);
        Some((center - pad, center + pad))
    } else {
        None
    };
    Some((planes, aabb))
}

/// Builds `(sides + 2)` half-space planes and AABB for an N-sided cylindrical bore prism.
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
    let n = usize::from(sides.clamp(5, 12));
    let u = ax.any_orthonormal_vector();
    let v = ax.cross(u);
    let mut planes = Vec::with_capacity(n + 2);
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let theta = std::f64::consts::TAU * (k as f64) / (n as f64);
        let dir = u * det::cos(theta) + v * det::sin(theta);
        planes.push((dir, dir.dot(point) + radius));
    }
    planes.push((ax, ax.dot(point + ax * depth)));
    planes.push((-ax, (-ax).dot(point - ax * 0.05)));
    let end = point + ax * depth;
    let pad = DVec3::splat(radius + 0.06);
    Some((planes, point.min(end) - pad, point.max(end) + pad))
}
