//! Where a staked folio rests (playtest 2026-12-11, symptom 7): the ground under the
//! crosshair and the height that puts its lowest members on the highest ground under
//! its footprint. The folio stays one rigid, level frame; settling lifts the whole
//! frame, it never drapes members onto a slope (the sheets share one datum).

use creeer_building::draft::WorldSlot;
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_physics::world::ray::ground_ray;
use creeer_sim::TerrainGround;
use creeer_terrain::Terrain;
use std::sync::Arc;

/// Builds the folio frame at `point`: `+Y` along the planet radius there, `+X` from
/// `dir` turned by `yaw` (rad) about that up. `dir` is a direction captured when the
/// stake began, transported onto this horizon by rejecting it from the local up; it
/// is never the live camera forward, so panning the view translates the folio to the
/// new aim point without rotating it.
pub(crate) fn stake_frame(point: DVec3, dir: DVec3, yaw: f64) -> Frame64 {
    let up = point.normalize_or(DVec3::Y);
    let base = (dir - up * dir.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector());
    let x = (DQuat::from_axis_angle(up, yaw) * base).normalize();
    let z = x.cross(up).normalize();
    let rotation = DQuat::from_mat3(&DMat3::from_cols(x, up, z)).normalize();
    Frame64::new(point, rotation)
}

/// The terrain surface under `point`, cast down along the local up: where a crosshair
/// on a body stakes the folio — on the ground beneath the body, not mid-air on its
/// surface. `None` when no terrain is found within reach below.
pub(crate) fn ground_below(point: DVec3, terrain: &Arc<Terrain>) -> Option<DVec3> {
    let up = point.normalize_or(DVec3::Y);
    ground_ray(
        &TerrainGround(Arc::clone(terrain)),
        point + up * 0.05,
        -up,
        32.0,
    )
    .map(|hit| hit.point)
}

/// How far (m, along the frame's up) the whole folio must rise so no member sinks into
/// the ground: a ray down under every slot's start, centre and end to the terrain,
/// the highest ground under the footprint against the lowest corner of the slot
/// sampled there. A deck over a gully rests on its banks.
pub(crate) fn settle_lift(frame: Frame64, slots: &[WorldSlot], terrain: &Arc<Terrain>) -> f64 {
    let up = frame.rotation * DVec3::Y;
    let ground = TerrainGround(Arc::clone(terrain));
    let mut lift: f64 = 0.0;
    for slot in slots {
        let bottom = slot
            .corners()
            .iter()
            .map(|corner| corner.dot(up))
            .fold(f64::INFINITY, f64::min);
        for at in [slot.start, slot.centre, slot.end] {
            if let Some(hit) = ground_ray(&ground, at + up * 4.0, -up, 8.0) {
                lift = lift.max(hit.point.dot(up) - bottom);
            }
        }
    }
    lift.max(0.0)
}
