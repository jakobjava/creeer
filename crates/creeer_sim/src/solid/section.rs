//! Topology & structural cross-section analysis for [`SolidBody`]:
//! - `connected_components`: shared-face polygon-overlap adjacency splits severed pieces cleanly
//!   into independent bodies.
//! - `slice_section`: exact planar cross-section area, centroid, and second moments for
//!   Eurocode-5 bending/compression fracture (`σ = N/A + M/W >= f_bending`) so trees and beams
//!   snap naturally under load without special-cased felling scripts.

use super::SolidBody;
use super::clip::ConvexCell;
use creeer_math::det;
use creeer_math::glam::{DVec2, DVec3};
use std::collections::VecDeque;

/// Maximum plane-to-plane gap treated as touching between adjacent cells (m): smaller than any
/// physical saw or cleave kerf (`>= 1 mm`), larger than floating-point seam error (`~1e-12 m`).
const TOUCH_EPS: f64 = 2e-4;
/// Minimum shared-face overlap area to count as structurally connected (m²): `1 mm²`.
const MIN_LINK_AREA: f64 = 1e-6;

/// Exact 2D planar cross-section of a [`SolidBody`] on a cutting plane `(origin, normal)`.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossSection {
    /// Plane origin and orthonormal basis `(u, v, normal)` in body-local coordinates.
    pub origin: DVec3,
    pub u: DVec3,
    pub v: DVec3,
    pub normal: DVec3,
    /// Total cross-section area (m²).
    pub area: f64,
    /// Area centroid in the plane's `(u, v)` coordinates (m).
    pub centroid: DVec2,
    /// Second moments of area about `centroid`: `I_uu = ∫(v - cv)² dA`, `I_vv = ∫(u - cu)² dA`,
    /// `I_uv = ∫(u - cu)(v - cv) dA` (m⁴).
    pub i_uu: f64,
    pub i_vv: f64,
    pub i_uv: f64,
    /// Extreme vertices of the cross-section in `(u, v)` coordinates (m).
    pub vertices: Vec<DVec2>,
}

impl CrossSection {
    /// Structural utilisation (`>= 1.0` fractures) under an axial compressive load `weight` (N)
    /// whose resultant acts at `load_at` in the section's `(u, v)` coordinates, with bending
    /// strength `f_bend` (Pa) and compressive strength `f_comp` (Pa).
    pub fn utilisation(&self, weight: f64, load_at: DVec2, f_bend: f64, f_comp: f64) -> f64 {
        if self.area <= 1e-9 || self.vertices.is_empty() {
            return f64::INFINITY;
        }
        let sigma_c = weight / self.area;
        let ecc = load_at - self.centroid;
        // Moment vector in (u, v) plane: M_u = weight * ecc.y, M_v = -weight * ecc.x.
        // Bending stress at r = (du, dv) from centroid: σ_m(r) = (M_u * dv - M_v * du) / I
        // Solved cleanly via the 2×2 second-moment matrix [I_vv  I_uv; I_uv  I_uu] * k = weight * ecc.
        let det_i = self.i_vv * self.i_uu - self.i_uv * self.i_uv;
        if det_i <= 1e-18 {
            return f64::INFINITY;
        }
        let ku = (self.i_uu * ecc.x - self.i_uv * ecc.y) * weight / det_i;
        let kv = (self.i_vv * ecc.y - self.i_uv * ecc.x) * weight / det_i;
        let max_bend = self
            .vertices
            .iter()
            .map(|&p| {
                let r = p - self.centroid;
                (ku * r.x + kv * r.y).abs()
            })
            .fold(0.0f64, f64::max);
        sigma_c / f_comp.max(1.0) + max_bend / f_bend.max(1.0)
    }

    /// Pivot point (in `(u, v)`) and unit fall direction (in `(u, v)`) when the section goes over
    /// under a load eccentric at `load_at`: folds along the asymmetric-bending curvature vector
    /// `I⁻¹ · ecc` (perpendicular to the thin holding hinge, Timoshenko).
    pub fn hinge(&self, load_at: DVec2) -> (DVec2, DVec2) {
        let ecc = load_at - self.centroid;
        let curv = DVec2::new(
            self.i_uu * ecc.x - self.i_uv * ecc.y,
            self.i_vv * ecc.y - self.i_uv * ecc.x,
        );
        let way = if curv.length_squared() > 1e-24 {
            curv.normalize()
        } else if ecc.length_squared() > 1e-12 {
            ecc.normalize()
        } else {
            DVec2::X
        };
        // Pivot at the remaining hinge's centroid (neutral axis): by positive-definiteness of I⁻¹,
        // `(load_at - centroid) · way > 0` whenever the load is eccentric, so gravity always
        // exerts a positive overturning torque into the notch.
        (self.centroid, way)
    }
}

impl SolidBody {
    /// Raw face-connected cell groups without mutating cut logs.
    pub(super) fn connected_components_raw(&self) -> Vec<Vec<ConvexCell>> {
        let n = self.cells.len();
        if n <= 1 {
            return if n == 1 {
                vec![self.cells.clone()]
            } else {
                Vec::new()
            };
        }
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for i in 0..n {
            for j in (i + 1)..n {
                if cells_connected(&self.cells[i], &self.cells[j]) {
                    adj[i].push(j);
                    adj[j].push(i);
                }
            }
        }
        let mut visited = vec![false; n];
        let mut out = Vec::new();
        for start in 0..n {
            if visited[start] {
                continue;
            }
            let mut queue = VecDeque::new();
            let mut group = Vec::new();
            visited[start] = true;
            queue.push_back(start);
            while let Some(u) = queue.pop_front() {
                group.push(self.cells[u].clone());
                for &v in &adj[u] {
                    if !visited[v] {
                        visited[v] = true;
                        queue.push_back(v);
                    }
                }
            }
            out.push(group);
        }
        out
    }

    /// Partitions `self.cells` into face-connected components. Returns `Vec<SolidBody>` of length
    /// 1 if the solid is still one piece, or `>= 2` independent solids if a cut severed it.
    /// Each split fragment records `SolidCut::KeepComponent` so `SolidSpec` replay is exact.
    pub fn connected_components(&self) -> Vec<SolidBody> {
        let groups = self.connected_components_raw();
        if groups.len() <= 1 {
            return if groups.len() == 1 {
                vec![self.clone()]
            } else {
                Vec::new()
            };
        }
        groups
            .into_iter()
            .map(|group| {
                let anchor = group
                    .iter()
                    .max_by(|a, b| a.volume.total_cmp(&b.volume))
                    .map_or(DVec3::ZERO, |c| c.centroid);
                let mut cuts = self.cuts.clone();
                cuts.push(super::SolidCut::KeepComponent { point: anchor });
                SolidBody {
                    base: self.base.clone(),
                    cuts,
                    cells: group,
                    material: self.material.clone(),
                    density: self.density,
                    grain: self.grain,
                    revision: self.revision.wrapping_add(1),
                }
            })
            .collect()
    }

    /// Slices `self` with the plane `(plane_p, plane_n)` and returns its exact [`CrossSection`].
    pub fn slice_section(&self, plane_p: DVec3, plane_n: DVec3) -> Option<CrossSection> {
        let n = plane_n.normalize_or_zero();
        if n == DVec3::ZERO {
            return None;
        }
        // Choose deterministic (u, v) aligned with world X/Y when n ≈ +Z.
        let ref_u = if n.z.abs() > 0.9 { DVec3::X } else { DVec3::Z };
        let u = (ref_u - n * ref_u.dot(n)).normalize();
        let v = n.cross(u);
        let d = n.dot(plane_p);

        let (mut area, mut mu, mut mv) = (0.0, 0.0, 0.0);
        let (mut i_uu0, mut i_vv0, mut i_uv0) = (0.0, 0.0, 0.0);
        let mut vertices = Vec::new();

        for cell in &self.cells {
            let poly = slice_cell_2d(cell, plane_p, n, u, v, d);
            if poly.len() < 3 {
                continue;
            }
            vertices.extend_from_slice(&poly);
            let m = poly.len();
            for k in 0..m {
                let (a, b) = (poly[k], poly[(k + 1) % m]);
                let cross = a.x * b.y - b.x * a.y;
                area += 0.5 * cross;
                mu += (a.x + b.x) * cross / 6.0;
                mv += (a.y + b.y) * cross / 6.0;
                i_vv0 += (a.x * a.x + a.x * b.x + b.x * b.x) * cross / 12.0;
                i_uu0 += (a.y * a.y + a.y * b.y + b.y * b.y) * cross / 12.0;
                i_uv0 += (2.0 * a.x * a.y + a.x * b.y + b.x * a.y + 2.0 * b.x * b.y) * cross / 24.0;
            }
        }
        if area <= 1e-9 {
            return None;
        }
        let centroid = DVec2::new(mu / area, mv / area);
        Some(CrossSection {
            origin: plane_p,
            u,
            v,
            normal: n,
            area,
            centroid,
            i_uu: (i_uu0 - area * centroid.y * centroid.y).max(0.0),
            i_vv: (i_vv0 - area * centroid.x * centroid.x).max(0.0),
            i_uv: i_uv0 - area * centroid.x * centroid.y,
            vertices,
        })
    }
}

/// Checks whether two convex cells share an opposing face with positive 2D overlap area.
fn cells_connected(a: &ConvexCell, b: &ConvexCell) -> bool {
    if !a.overlaps_box(b.bounds.0, b.bounds.1, TOUCH_EPS) {
        return false;
    }
    for fa in &a.faces {
        for fb in &b.faces {
            if fa.normal.dot(fb.normal) > -0.99 || (fa.offset + fb.offset).abs() > TOUCH_EPS {
                continue;
            }
            let n = fa.normal;
            let u = n.any_orthonormal_vector();
            let v = n.cross(u);
            let origin = n * fa.offset;
            let proj = |cell: &ConvexCell, ring: &[usize]| -> Vec<DVec2> {
                ring.iter()
                    .map(|&idx| {
                        let r = cell.vertices[idx] - origin;
                        DVec2::new(r.dot(u), r.dot(v))
                    })
                    .collect()
            };
            let poly_a = proj(a, &fa.ring);
            // Reverse fb's ring so both polygons are CCW in `(u, v)`.
            let mut poly_b = proj(b, &fb.ring);
            poly_b.reverse();
            if overlap_area_2d(&poly_a, &poly_b) >= MIN_LINK_AREA {
                return true;
            }
        }
    }
    false
}

/// 2D Sutherland–Hodgman intersection area of two CCW convex polygons.
fn overlap_area_2d(subject: &[DVec2], clip: &[DVec2]) -> f64 {
    if subject.len() < 3 || clip.len() < 3 {
        return 0.0;
    }
    let mut poly = subject.to_vec();
    let m = clip.len();
    for k in 0..m {
        if poly.is_empty() {
            return 0.0;
        }
        let (a, b) = (clip[k], clip[(k + 1) % m]);
        let edge = b - a;
        let inside = |p: DVec2| edge.perp_dot(p - a) >= -1e-9;
        let mut out = Vec::with_capacity(poly.len() + 1);
        for i in 0..poly.len() {
            let (curr, prev) = (poly[i], poly[(i + poly.len() - 1) % poly.len()]);
            let (in_c, in_p) = (inside(curr), inside(prev));
            if in_c != in_p {
                let d_p = edge.perp_dot(prev - a);
                let d_c = edge.perp_dot(curr - a);
                let t = (d_p / (d_p - d_c)).clamp(0.0, 1.0);
                out.push(prev.lerp(curr, t));
            }
            if in_c {
                out.push(curr);
            }
        }
        poly = out;
    }
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        sum += p.x * q.y - q.x * p.y;
    }
    0.5 * sum.abs()
}

/// Intersects `cell` with plane `n · x = d` and returns a CCW 2D polygon in `(u, v)`.
fn slice_cell_2d(
    cell: &ConvexCell,
    origin: DVec3,
    n: DVec3,
    u: DVec3,
    v: DVec3,
    d: f64,
) -> Vec<DVec2> {
    let dists: Vec<f64> = cell.vertices.iter().map(|&p| n.dot(p) - d).collect();
    // Half-open convention: require at least one vertex strictly on the +n side so cells sharing
    // a coplanar seam at `d` are never double-counted.
    if dists.iter().all(|&s| s > 1e-9) || dists.iter().all(|&s| s <= 1e-9) {
        return Vec::new();
    }
    let mut pts: Vec<DVec2> = Vec::new();
    let project = |p: DVec3| {
        let rel = p - origin;
        DVec2::new(rel.dot(u), rel.dot(v))
    };
    let mut push_dedup = |pt: DVec2| {
        if !pts.iter().any(|q| q.distance_squared(pt) < 1e-12) {
            pts.push(pt);
        }
    };
    for f in &cell.faces {
        let m = f.ring.len();
        for k in 0..m {
            let (ia, ib) = (f.ring[k], f.ring[(k + 1) % m]);
            let (da, db) = (dists[ia], dists[ib]);
            if da.abs() <= 1e-9 {
                push_dedup(project(cell.vertices[ia]));
            }
            if (da < -1e-9 && db > 1e-9) || (da > 1e-9 && db < -1e-9) {
                let t = (da / (da - db)).clamp(0.0, 1.0);
                push_dedup(project(cell.vertices[ia].lerp(cell.vertices[ib], t)));
            }
        }
    }
    if pts.len() < 3 {
        return Vec::new();
    }
    #[allow(clippy::cast_precision_loss)]
    let c = pts.iter().copied().sum::<DVec2>() / pts.len() as f64;
    pts.sort_by(|a, b| {
        let aa = det::atan2(a.y - c.y, a.x - c.x);
        let ab = det::atan2(b.y - c.y, b.x - c.x);
        aa.total_cmp(&ab)
    });
    pts
}
