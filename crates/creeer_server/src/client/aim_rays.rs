//! Analytical ray intersection helpers for structure members and editable compound-convex solids.

use creeer_math::glam::{DMat3, DQuat, DVec3};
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
        return capsule_ray(origin, direction, (a, b), r);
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

/// Ray hit distance (m) against a capsule of radius `r` around segment `(a, b)`.
pub(super) fn capsule_ray(
    origin: DVec3,
    direction: DVec3,
    (a, b): (DVec3, DVec3),
    r: f64,
) -> Option<f64> {
    let axis = b - a;
    let (l2, da) = (axis.length_squared(), direction.dot(axis));
    let w = origin - a;
    let denominator = l2 - da * da;
    let s = if denominator.abs() < 1e-12 * l2 {
        (w.dot(axis) / l2).clamp(0.0, 1.0)
    } else {
        ((w.dot(axis) - da * direction.dot(w)) / denominator).clamp(0.0, 1.0)
    };
    let on_axis = a + axis * s;
    let t = (on_axis - origin).dot(direction);
    let gap = (origin + direction * t - on_axis).length();
    (gap <= r && t >= 0.0).then(|| (t - (r * r - gap * gap).sqrt()).max(0.0))
}

/// Exact ray hit distance (m) against a replicated `Kind::Solid` body.
pub(super) fn solid_ray(
    spec_bytes: &[u8],
    pose: creeer_net::interp::Pose,
    origin: DVec3,
    direction: DVec3,
    length: f64,
) -> Option<f64> {
    let spec: creeer_sim::solid::codec::SolidSpec =
        creeer_math::codec::Reader::new(spec_bytes).get().ok()?;
    let body = creeer_sim::solid::SolidBody::from_spec(spec);
    let inv = pose.orientation.conjugate();
    let hit = body.raycast(
        inv * (origin - pose.position),
        (inv * direction).normalize_or(DVec3::NEG_Z),
        length,
    )?;
    Some(hit.distance)
}
