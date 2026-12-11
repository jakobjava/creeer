//! Analytical ray intersection helpers for structure members and editable compound-convex solids.

use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_physics::world::ray::capsule_ray;
use creeer_physics::world::shape::Shape;

/// Ray hit distance (m) against one structure member: its exact oriented box when rectangular
/// (`rect`), else a capsule of radius `r` round `(a, b)`.
pub(super) fn member_ray(
    origin: DVec3,
    direction: DVec3,
    (a, b): (DVec3, DVec3),
    r: f64,
    rect: Option<([f64; 2], DVec3)>,
) -> Option<f64> {
    let Some(([hy, hz], yh)) = rect else {
        return capsule_ray(origin, direction, (a, b), r).map(|(t, _)| t);
    };
    let along = b - a;
    let len = along.length();
    let x = (len > 1e-6).then(|| along / len)?;
    let y = (yh - x * yh.dot(x))
        .try_normalize()
        .unwrap_or_else(|| x.any_orthonormal_vector());
    let rot = DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y)));
    let half = DVec3::new(0.5 * len, hy, hz);
    Shape::Box { half }
        .ray(0.5 * (a + b), rot, origin, direction)
        .map(|(t, _)| t)
}

/// Exact ray hit distance (m) against an already-decoded editable solid body (the caller
/// owns the decode-once cache; decoding here per ray was the 2026-12-11 aim cost).
pub(super) fn solid_ray(
    body: &creeer_sim::solid::SolidBody,
    pose: creeer_net::interp::Pose,
    origin: DVec3,
    direction: DVec3,
    length: f64,
) -> Option<f64> {
    let inv = pose.orientation.conjugate();
    let hit = body.raycast(
        inv * (origin - pose.position),
        (inv * direction).normalize_or(DVec3::NEG_Z),
        length,
    )?;
    Some(hit.distance)
}
