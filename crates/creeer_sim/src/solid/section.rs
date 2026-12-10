//! Topology & structural cross-section analysis for [`SolidBody`]:
//! - `connected_components`: shared-face polygon-overlap adjacency splits severed pieces cleanly
//!   into independent bodies.
//! - `slice_section`: exact planar cross-section area, centroid, second moments and outline
//!   polygons, judged by the plastic stress block (`plastic.rs`, ADR-0047) so trees and beams
//!   go over under load without special-cased felling scripts.

use super::SolidBody;
use super::clip::ConvexCell;
use creeer_math::det;
use creeer_math::glam::{DVec2, DVec3};
use std::collections::VecDeque;

/// Maximum plane-to-plane gap treated as touching between adjacent cells (m).
/// This is a numerical seam tolerance, not a physical kerf scale: cells
/// from one split share their plane to floating-point accuracy
/// (`~1e-12 m` at metre scale), so 1 um sits orders above seam noise and
/// below the smallest kerf the slab builder emits (2 um, `ops.rs`) —
/// a 0.15 mm razor kerf severs instead of floating as one body (M3).
const TOUCH_EPS: f64 = 1e-6;
/// Minimum shared-face overlap area to count as structurally connected
/// (m²): 0.01 mm² (a 0.1 mm square). A visible 0.8 mm² wood strand holds
/// newtons at green-wood tension and must link its cells (M3); the
/// threshold stays far above shared-face projection noise (~1e-12 m²).
const MIN_LINK_AREA: f64 = 1e-8;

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
    /// The cross-section as one outline polygon per sliced cell, in `(u, v)` coordinates (m):
    /// what the plastic stress block (`plastic.rs`) integrates over.
    pub polygons: Vec<Vec<DVec2>>,
}

impl CrossSection {
    /// Structural utilisation (`>= 1.0` the section lets go) under an axial compressive load
    /// `weight` (N) whose resultant acts at `load_at` in the section's `(u, v)` coordinates,
    /// with tensile (bending) strength `f_bend` (Pa) and compressive strength `f_comp` (Pa)
    /// along the grain: the plastic stress block of `plastic.rs`.
    pub fn utilisation(&self, weight: f64, load_at: DVec2, f_bend: f64, f_comp: f64) -> f64 {
        super::plastic::utilisation(
            &super::plastic::PlasticSection {
                polygons: &self.polygons,
                centroid: self.centroid,
                jxx: self.i_vv,
                jyy: self.i_uu,
                jxy: self.i_uv,
            },
            weight,
            load_at,
            f_bend,
            f_comp,
        )
    }

    /// Pivot point (in `(u, v)`) and unit fall direction (in `(u, v)`) when the section goes over
    /// under a load eccentric at `load_at`: the way the stress rises (`I⁻¹ · ecc`, Timoshenko).
    /// The pivot is the hinge's back edge (the section's extreme against `way`), where the
    /// holding fibres tear last: ahead of it the felled hull's base ramps up at the notch's
    /// opening — the face cut's void — so no part of the trunk's bottom rests on the stump to
    /// balance it upright, and the trunk turns over the hinge line toward `way` (measured in
    /// `play::lumberjack`: a mid-section pivot let trunks stand balanced on the stump).
    pub fn hinge(&self, load_at: DVec2) -> (DVec2, DVec2) {
        let ecc = load_at - self.centroid;
        // `curv` is det(J) * J^-1 * ecc (the adjugate form), so its
        // direction is the stress gradient at any section size. Judge it
        // against its own scale `tr(J) * |ecc|` (same m^5 units), not an
        // absolute threshold that misfires on millimetre sections (M8).
        let curv = DVec2::new(
            self.i_uu * ecc.x - self.i_uv * ecc.y,
            self.i_vv * ecc.y - self.i_uv * ecc.x,
        );
        let scale = (self.i_uu + self.i_vv) * ecc.length();
        let way = if scale > 0.0 && curv.length() > scale * 1e-9 {
            curv.normalize()
        } else if ecc.length_squared() > 1e-12 {
            ecc.normalize()
        } else {
            DVec2::X
        };
        let back = self
            .vertices
            .iter()
            .map(|&p| (p - self.centroid).dot(way))
            .fold(f64::INFINITY, f64::min);
        let point = if back.is_finite() {
            self.centroid + way * back
        } else {
            self.centroid
        };
        (point, way)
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
                    // Fragments keep the parent's pith axis (both sides of the sever show
                    // the same rings); their own recenter translates it with the cells.
                    pith: self.pith.clone(),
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
        let mut polygons = Vec::new();

        for cell in &self.cells {
            let poly = slice_cell_2d(cell, plane_p, n, u, v, d);
            if poly.len() < 3 {
                continue;
            }
            vertices.extend_from_slice(&poly);
            polygons.push(poly.clone());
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
            polygons,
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
