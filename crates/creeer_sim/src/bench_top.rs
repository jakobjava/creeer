//! A work surface measured from a solid's own cells (G3 bench view, ADR 00XX):
//! the topmost near-horizontal face cluster of an aimed solid, if it is a
//! surface a person could work on standing at it. This is shape measurement
//! only — it never asks what the solid is made of or what it is for (LAWS 7):
//! any solid whose top meets the numbers below qualifies, and the same
//! predicate is the client's entry preview and the server's validation, so
//! the two can never disagree about what was entered on.
//!
//! The solid's cells are body-local; the caller gives its world pose
//! (`position`/`turn`, the same pose the aim raycast uses in
//! `creeer_server`'s client aim: world = `position + turn * local`), and the
//! aim, feet and shoulders points in the world frame. `feet` also fixes world
//! up (the planet frame's radial up, as everywhere else; a flat test world at
//! the origin falls back to +Y).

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

/// One face of the topmost cluster, in the world frame.
struct Face {
    centre: DVec3,
    normal: DVec3,
    area: f64,
    /// Height of the face centre over the feet along world up (m).
    height: f64,
    /// The face's world vertices (for the measured extent along the axis).
    verts: Vec<DVec3>,
}

/// The work surface `body` (at world pose `position`/`turn`) offers at
/// `aim_point`, for a person standing with feet at `feet` and shoulders at
/// `shoulders`, or none when the aimed solid's top is no such surface: its
/// topmost near-horizontal cluster must be level within 10 degrees, coplanar
/// within 5 mm, at least 0.10 m², 0.70–1.10 m over the feet, and the aim
/// within an arm's length ([`ARM`]) of the shoulders. Runs once per entry
/// ask, over the aimed body's cells only.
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
    if (aim_point - shoulders).length() > ARM {
        return None;
    }
    let up_world = feet.try_normalize().unwrap_or(DVec3::Y);
    let cells = body.cells();
    let mut level: Vec<Face> = Vec::new();
    for cell in cells.iter() {
        for (i, face) in cell.faces.iter().enumerate() {
            let normal = turn * face.normal;
            if normal.length_squared() < 1e-12 || normal.dot(up_world) < LEVEL {
                continue;
            }
            let area = cell.face_area(i);
            if area <= 0.0 {
                continue;
            }
            let centre_local =
                face.ring.iter().map(|&v| cell.vertices[v]).sum::<DVec3>() / face.ring.len() as f64;
            let centre = position + turn * centre_local;
            let verts = face
                .ring
                .iter()
                .map(|&v| position + turn * cell.vertices[v])
                .collect();
            level.push(Face {
                centre,
                normal,
                area,
                height: (centre - feet).dot(up_world),
                verts,
            });
        }
    }
    let topmost = level
        .iter()
        .map(|f| f.height)
        .fold(f64::NEG_INFINITY, f64::max);
    if !topmost.is_finite() {
        return None;
    }
    let cluster: Vec<&Face> = level
        .iter()
        .filter(|f| topmost - f.height <= COPLANAR)
        .collect();
    let area: f64 = cluster.iter().map(|f| f.area).sum();
    if area < LEAST_AREA {
        return None;
    }
    let normal_sum: DVec3 = cluster.iter().map(|f| f.normal * f.area).sum();
    let up = normal_sum.try_normalize()?;
    let plane_point: DVec3 = cluster.iter().map(|f| f.centre * f.area).sum::<DVec3>() / area;
    let height = (plane_point - feet).dot(up_world);
    if !(HEIGHT.0..=HEIGHT.1).contains(&height) {
        return None;
    }
    // The aim on the plane: the stance point the camera looks at.
    let point = aim_point - up * (aim_point - plane_point).dot(up);
    let tangent = principal_axis(&cluster, plane_point, up);
    let (mut span_min, mut span_max) = (f64::INFINITY, f64::NEG_INFINITY);
    for f in &cluster {
        for v in &f.verts {
            let s = (*v - point).dot(tangent);
            span_min = span_min.min(s);
            span_max = span_max.max(s);
        }
    }
    Some(BenchTop {
        point,
        up,
        tangent,
        area,
        span_min,
        span_max,
    })
}

/// The principal axis of the cluster's faces in its plane: the direction the
/// surface runs longest (the covariance's largest eigenvector over the
/// cluster's face vertices about the surface centre, computed in the plane's
/// own basis so it is exact `f64` arithmetic, sign canonicalised in that
/// basis for determinism). Vertices rather than centres because a one-face
/// top (a single slab) has exactly one centre and no axis at all, while its
/// corners still run longest the long way.
fn principal_axis(cluster: &[&Face], mean: DVec3, up: DVec3) -> DVec3 {
    let (u, v) = up.any_orthonormal_pair();
    let (mut suu, mut suv, mut svv) = (0.0, 0.0, 0.0);
    for f in cluster {
        for vert in &f.verts {
            let d = *vert - mean;
            let (x, y) = (d.dot(u), d.dot(v));
            suu += x * x;
            suv += x * y;
            svv += y * y;
        }
    }
    // The eigenvector at angle theta = 0.5 * atan2(2 suv, suu - svv) (an
    // isotropic cluster has atan2(0, 0) = 0, taking the basis's first axis).
    let theta = 0.5 * creeer_math::det::atan2(2.0 * suv, suu - svv);
    let (sin, cos) = creeer_math::det::sin_cos(theta);
    let (tx, ty) = (cos, sin);
    let tangent = u * tx + v * ty;
    if tx < 0.0 || (tx == 0.0 && ty < 0.0) {
        -tangent
    } else {
        tangent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{FaceSurface, SolidBase};

    /// A wooden box of the given half extents (m), centred on its origin.
    fn slab(half: DVec3) -> SolidBody {
        SolidBody::from_base(
            SolidBase::Box {
                half,
                surface: FaceSurface::CutWood,
            },
            "spruce_c24",
            500.0,
            Some(DVec3::X),
        )
    }

    const FEET: DVec3 = DVec3::ZERO;
    /// Shoulders above the feet, in reach of a 0.90 m top (m).
    fn shoulders() -> DVec3 {
        DVec3::new(0.1, 1.45, 0.3)
    }
    fn aim() -> DVec3 {
        DVec3::new(0.1, 0.9, 0.05)
    }

    #[test]
    fn a_level_top_at_bench_height_qualifies() {
        // 0.80 x 0.50 m top (0.40 m2) with its surface 0.90 m over the feet.
        let body = slab(DVec3::new(0.4, 0.05, 0.25));
        let top = bench_top(
            &body,
            DVec3::new(0.0, 0.85, 0.0),
            DQuat::IDENTITY,
            aim(),
            FEET,
            shoulders(),
        )
        .expect("a 0.90 m, 0.4 m2 top is a work surface");
        assert!((top.area - 0.4).abs() < 1e-9, "area {}", top.area);
        assert!((top.point.y - 0.9).abs() < 1e-9, "point {}", top.point);
        assert!((top.up - DVec3::Y).length() < 1e-9, "up {}", top.up);
        // The long axis is the principal axis, and the stance point lies
        // within the measured extent it runs.
        assert!(top.tangent.x.abs() > 0.99, "tangent {}", top.tangent);
        assert!(
            top.span_min < 0.0 && top.span_max > 0.0,
            "span {}..{}",
            top.span_min,
            top.span_max
        );
        assert!((top.span_max - top.span_min - 0.8).abs() < 1e-9);
    }

    #[test]
    fn a_slope_past_ten_degrees_is_no_top() {
        let body = slab(DVec3::new(0.4, 0.05, 0.25));
        let tilt = DQuat::from_axis_angle(DVec3::X, 20.0_f64.to_radians());
        assert!(
            bench_top(
                &body,
                DVec3::new(0.0, 0.85, 0.0),
                tilt,
                aim(),
                FEET,
                shoulders()
            )
            .is_none(),
            "a top 20 degrees off level is a ramp, not a bench"
        );
    }

    #[test]
    fn a_top_under_a_tenth_of_a_square_metre_is_no_bench() {
        // 0.25 x 0.20 m = 0.05 m2.
        let body = slab(DVec3::new(0.125, 0.05, 0.1));
        assert!(
            bench_top(
                &body,
                DVec3::new(0.0, 0.85, 0.0),
                DQuat::IDENTITY,
                aim(),
                FEET,
                shoulders()
            )
            .is_none()
        );
    }

    #[test]
    fn a_top_outside_bench_height_is_no_bench() {
        let body = slab(DVec3::new(0.4, 0.05, 0.25));
        // Surface at 1.40 m: a shelf overhead.
        assert!(
            bench_top(
                &body,
                DVec3::new(0.0, 1.35, 0.0),
                DQuat::IDENTITY,
                DVec3::new(0.1, 1.4, 0.05),
                FEET,
                DVec3::new(0.1, 1.45, 0.3)
            )
            .is_none(),
            "1.40 m is above the 1.10 m limit"
        );
        // Surface at 0.50 m: knee height, a stool, not a bench top.
        assert!(
            bench_top(
                &body,
                DVec3::new(0.0, 0.45, 0.0),
                DQuat::IDENTITY,
                DVec3::new(0.1, 0.5, 0.05),
                FEET,
                DVec3::new(0.1, 1.0, 0.3)
            )
            .is_none(),
            "0.50 m is below the 0.70 m limit"
        );
    }

    #[test]
    fn an_aim_beyond_arms_reach_is_no_stance() {
        let body = slab(DVec3::new(0.4, 0.05, 0.25));
        let far = DVec3::new(0.1, 1.45, 1.2);
        assert!(
            bench_top(
                &body,
                DVec3::new(0.0, 0.85, 0.0),
                DQuat::IDENTITY,
                aim(),
                FEET,
                far
            )
            .is_none(),
            "the aim is {} m from the shoulders, beyond ARM {ARM}",
            (aim() - far).length()
        );
    }

    #[test]
    fn the_pose_turns_the_measurement_and_the_camera_looks_down_sixty_degrees() {
        // The same slab yawed a quarter turn: its long axis now runs along Z.
        let body = slab(DVec3::new(0.4, 0.05, 0.25));
        let yaw = DQuat::from_axis_angle(DVec3::Y, std::f64::consts::FRAC_PI_2);
        let top = bench_top(
            &body,
            DVec3::new(0.0, 0.85, 0.0),
            yaw,
            aim(),
            FEET,
            shoulders(),
        )
        .expect("yaw does not unlevel a top");
        assert!(top.tangent.z.abs() > 0.99, "tangent {}", top.tangent);
        // The bench camera stands 0.60 m from the anchor, pitched down 60
        // degrees, on the player's side of the bench.
        let (pos, fwd) = top.view_from(0.0, DVec3::new(0.0, 1.0, -2.0));
        assert!(
            ((pos - top.point).length() - 0.60).abs() < 0.01,
            "camera {} from the anchor",
            (pos - top.point).length()
        );
        let pitch_down = -fwd.dot(top.up);
        assert!(
            (pitch_down - 0.866).abs() < 0.01,
            "cos of the pitch-down {}",
            pitch_down
        );
        assert!(pos.z < top.point.z, "the camera is on the player's side");
    }
}
