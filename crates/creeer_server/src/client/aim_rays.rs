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

/// A decoded editable solid for aiming: its exact body, and the bounding sphere about its
/// pose origin (m) that its local bounds lie within — the cull before its raycast.
#[derive(Debug)]
pub(super) struct SolidAim {
    pub(super) body: creeer_sim::solid::SolidBody,
    pub(super) radius: f64,
}

/// A decoded solid from its spec bytes, with the bounding sphere about its origin (m).
pub(super) fn decode_solid(spec: &[u8]) -> Option<SolidAim> {
    let spec: creeer_sim::solid::codec::SolidSpec =
        creeer_math::codec::Reader::new(spec).get().ok()?;
    let body = creeer_sim::solid::SolidBody::from_spec(spec);
    let (lo, hi) = body.bounds()?;
    let mut radius = 0.0_f64;
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                radius = radius.max(DVec3::new(x, y, z).length());
            }
        }
    }
    Some(SolidAim { body, radius })
}
