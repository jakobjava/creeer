//! A work surface measured from a solid's cells, an oriented box, or a set of
//! oriented boxes (e.g. a built structure's members; G3 bench view, ADR 00XX):
//! the topmost qualifying near-horizontal face cluster of an aimed body, if it
//! is a surface a person could work on standing at it. This is shape
//! measurement only — it never asks what the body is made of or what it is for
//! (LAWS 7): any body whose top meets the numbers below qualifies, and the same
//! predicate is the client's entry preview and the server's validation, so
//! the two can never disagree about what was entered on.
//!
//! All helpers evaluate in the world frame (`position`/`turn` match
//! `creeer_server`'s client aim: world = `position + turn * local`); `feet`
//! fixes world up (planet radial up, falling back to +Y at the origin).

use crate::reach::ARM;
use crate::solid::SolidBody;
use creeer_math::glam::{DQuat, DVec3};

/// How level a face can be and still be a top (the cosine of 10 degrees).
const LEVEL: f64 = 0.984_807_753_012_208;
/// How far apart two faces of one surface may sit along its normal (m): 5 mm.
const COPLANAR: f64 = 0.005;
/// The smallest surface worth leaning over (m²).
const LEAST_AREA: f64 = 0.10;
/// Surface height above the feet (m): a bench top a standing person's hands
/// work at, neither a floor nor a shelf overhead.
const HEIGHT: (f64, f64) = (0.70, 1.10);
/// The bench camera's height above the surface (m) and its offset back
/// toward the player (m): about 0.60 m from the surface, pitched down about
/// 60 degrees (atan(0.52 / 0.30)).
const CAMERA_UP: f64 = 0.52;
const CAMERA_BACK: f64 = 0.30;

/// A measured work surface (world frame): the aim projected on its plane, its
/// normal, its principal axis, its area, and how far its faces run along that
/// axis either way from the point (m, for sliding along it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BenchTop {
    pub point: DVec3,
    pub up: DVec3,
    pub tangent: DVec3,
    pub area: f64,
    pub span_min: f64,
    pub span_max: f64,
}

impl BenchTop {
    /// Where the bench camera stands to look at this surface slid `slide` m
    /// along its axis from `point`: `(position, forward)`, the camera
    /// `CAMERA_UP` above the surface and `CAMERA_BACK` back toward `toward`
    /// (the avatar, so the back offset is on the player's side of the bench,
    /// along the tangent at a bench end and across it at the long edge).
    /// Forward looks at the slid anchor; both are world frame, `f64`.
    pub fn view_from(&self, slide: f64, toward: DVec3) -> (DVec3, DVec3) {
        let anchor = self.point + self.tangent * slide;
        let back = (toward - anchor)
            .reject_from(self.up)
            .try_normalize()
            .unwrap_or_else(|| -self.tangent);
        let position = anchor + self.up * CAMERA_UP + back * CAMERA_BACK;
        let forward = (anchor - position).normalize_or(-self.up);
        (position, forward)
    }
}

/// One world-frame candidate face for a work surface.
#[derive(Clone, Debug)]
pub struct TopFace {
    pub centre: DVec3,
    pub normal: DVec3,
    pub area: f64,
    pub verts: Vec<DVec3>,
}

/// The work surface `body` (at world `position`/`turn`) offers at `aim_point`:
/// topmost qualifying near-horizontal cluster (level within 10°, coplanar
/// within 5 mm, area ≥ 0.10 m², 0.70–1.10 m over `feet`, aim within [`ARM`] of
/// `shoulders`).
pub fn bench_top(
    body: &SolidBody,
    position: DVec3,
    turn: DQuat,
    aim_point: DVec3,
    feet: DVec3,
    shoulders: DVec3,
) -> Option<BenchTop> {
    if !aim_point.is_finite() || !feet.is_finite() || !shoulders.is_finite() {
        return None;
    }
    let up_world = feet.try_normalize().unwrap_or(DVec3::Y);
    let mut faces: Vec<TopFace> = Vec::new();
    for cell in body.cells().iter() {
        for (i, face) in cell.faces.iter().enumerate() {
            let normal = turn * face.normal;
            if normal.length_squared() < 1e-12 || normal.dot(up_world) < LEVEL {
                continue;
            }
            let area = cell.face_area(i);
            if area <= 0.0 || face.ring.is_empty() {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let local_c =
                face.ring.iter().map(|&v| cell.vertices[v]).sum::<DVec3>() / face.ring.len() as f64;
            faces.push(TopFace {
                centre: position + turn * local_c,
                normal,
                area,
                verts: face
                    .ring
                    .iter()
                    .map(|&v| position + turn * cell.vertices[v])
                    .collect(),
            });
        }
    }
    bench_top_from_faces(&faces, aim_point, feet, shoulders)
}

/// The work surface a single oriented box (at world `position`/`turn`, with
/// `half` extents) offers at `aim_point`, using the same rules as [`bench_top`].
pub fn bench_top_box(
    position: DVec3,
    turn: DQuat,
    half: DVec3,
    aim_point: DVec3,
    feet: DVec3,
    shoulders: DVec3,
) -> Option<BenchTop> {
    bench_top_boxes(&[(position, turn, half)], aim_point, feet, shoulders)
}

/// The work surface a set of world-space oriented boxes `(centre, turn, half)`
/// (e.g. a built structure's members) offers at `aim_point`, using the same
/// rules as [`bench_top`].
pub fn bench_top_boxes(
    boxes: &[(DVec3, DQuat, DVec3)],
    aim_point: DVec3,
    feet: DVec3,
    shoulders: DVec3,
) -> Option<BenchTop> {
    if !aim_point.is_finite() || !feet.is_finite() || !shoulders.is_finite() {
        return None;
    }
    let up_world = feet.try_normalize().unwrap_or(DVec3::Y);
    let faces: Vec<TopFace> = boxes
        .iter()
        .filter_map(|&(pos, turn, half)| box_top_face(pos, turn, half, up_world))
        .collect();
    bench_top_from_faces(&faces, aim_point, feet, shoulders)
}

/// The single upward-facing face of an oriented box (if any face is within 10°
/// of `up_world` and all extents are positive and finite).
fn box_top_face(position: DVec3, turn: DQuat, half: DVec3, up_world: DVec3) -> Option<TopFace> {
    if !position.is_finite() || !turn.is_finite() || !half.is_finite() {
        return None;
    }
    if half.x <= 0.0 || half.y <= 0.0 || half.z <= 0.0 {
        return None;
    }
    for k in 0..3 {
        for s in [-1.0, 1.0] {
            let local_n = DVec3::AXES[k] * s;
            let normal = turn * local_n;
            if normal.dot(up_world) < LEVEL {
                continue;
            }
            let (a, b) = ((k + 1) % 3, (k + 2) % 3);
            let (ha, hb, hn) = (half[a], half[b], half[k]);
            let centre_local = local_n * hn;
            let (u, v) = (DVec3::AXES[a] * ha, DVec3::AXES[b] * hb);
            let verts = vec![
                position + turn * (centre_local - u - v),
                position + turn * (centre_local + u - v),
                position + turn * (centre_local + u + v),
                position + turn * (centre_local - u + v),
            ];
            return Some(TopFace {
                centre: position + turn * centre_local,
                normal,
                area: 4.0 * ha * hb,
                verts,
            });
        }
    }
    None
}

/// Evaluates world-frame candidate faces for a qualifying work surface: walks
/// coplanar clusters from highest downward, skipping tiny raised features
/// (< [`LEAST_AREA`], e.g. a bench hook batten) above the actual surface, and
/// checks that the topmost qualifying cluster lies within [`HEIGHT`].
pub fn bench_top_from_faces(
    faces: &[TopFace],
    aim_point: DVec3,
    feet: DVec3,
    shoulders: DVec3,
) -> Option<BenchTop> {
    if !aim_point.is_finite() || !feet.is_finite() || !shoulders.is_finite() {
        return None;
    }
    let up_world = feet.try_normalize().unwrap_or(DVec3::Y);
    let leaning = crate::reach::stooped(shoulders, up_world, aim_point);
    if (aim_point - leaning).length() > ARM {
        return None;
    }
    let mut level: Vec<(&TopFace, f64)> = faces
        .iter()
        .filter_map(|f| {
            let ok = f.area.is_finite()
                && f.area > 0.0
                && !f.verts.is_empty()
                && f.centre.is_finite()
                && f.normal.is_finite()
                && f.normal.length_squared() >= 1e-12
                && f.normal.dot(up_world) >= LEVEL;
            ok.then(|| (f, (f.centre - feet).dot(up_world)))
        })
        .collect();
    level.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut start = 0;
    while start < level.len() {
        let topmost = level[start].1;
        let mut end = start;
        while end < level.len() && topmost - level[end].1 <= COPLANAR {
            end += 1;
        }
        let cluster = &level[start..end];
        let area: f64 = cluster.iter().map(|(f, _)| f.area).sum();
        if area >= LEAST_AREA {
            let normal_sum: DVec3 = cluster.iter().map(|(f, _)| f.normal * f.area).sum();
            let up = normal_sum.try_normalize()?;
            let plane_point = cluster
                .iter()
                .map(|(f, _)| f.centre * f.area)
                .sum::<DVec3>()
                / area;
            if !(HEIGHT.0..=HEIGHT.1).contains(&(plane_point - feet).dot(up_world)) {
                return None;
            }
            let point = aim_point - up * (aim_point - plane_point).dot(up);
            let tangent = principal_axis(cluster, plane_point, up);
            let (mut span_min, mut span_max) = (f64::INFINITY, f64::NEG_INFINITY);
            for (f, _) in cluster {
                for v in &f.verts {
                    let s = (*v - point).dot(tangent);
                    span_min = span_min.min(s);
                    span_max = span_max.max(s);
                }
            }
            return Some(BenchTop {
                point,
                up,
                tangent,
                area,
                span_min,
                span_max,
            });
        }
        start = end;
    }
    None
}

/// Principal axis of the cluster's face vertices in its plane (largest
/// covariance eigenvector in the plane's basis, sign canonicalised).
fn principal_axis(cluster: &[(&TopFace, f64)], mean: DVec3, up: DVec3) -> DVec3 {
    let (u, v) = up.any_orthonormal_pair();
    let (mut suu, mut suv, mut svv) = (0.0, 0.0, 0.0);
    for (f, _) in cluster {
        for vert in &f.verts {
            let d = *vert - mean;
            let (x, y) = (d.dot(u), d.dot(v));
            suu += x * x;
            suv += x * y;
            svv += y * y;
        }
    }
    let theta = 0.5 * creeer_math::det::atan2(2.0 * suv, suu - svv);
    let (sin, cos) = creeer_math::det::sin_cos(theta);
    let tangent = u * cos + v * sin;
    if cos < 0.0 || (cos == 0.0 && sin < 0.0) {
        -tangent
    } else {
        tangent
    }
}

#[cfg(test)]
#[path = "bench_top_tests.rs"]
mod tests;
