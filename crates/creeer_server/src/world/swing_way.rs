//! The way a tool's head goes as it lands.

use super::*;
use creeer_sim::reach;

/// As far below the shoulders as the hands hang, and a hand's breadth (m): lower nothing is swung
/// at level.
const LEVEL_TO: f64 = 0.85;

impl ServerWorld {
    /// The way the head of a tool swung by one standing at `centre` (`up` theirs) goes as it
    /// lands at `at` on body `on`: over the shoulder, across the radius from it, forward and
    /// down. What stands upright before them, where that would only glance down its face, they
    /// swing at level instead, squarer to it.
    pub(super) fn swung_way(
        &self,
        (centre, up): (DVec3, DVec3),
        on: Option<EntityId>,
        at: DVec3,
    ) -> DVec3 {
        let from = reach::shoulders(centre, up);
        let r = (at - from).normalize();
        let axis = r.cross(up).normalize_or_zero();
        let over = if axis == DVec3::ZERO {
            -up
        } else {
            axis.cross(r)
        };
        let over = if over.dot(up) > 0.0 { -over } else { over };
        let level = (at - centre).reject_from(up).normalize_or_zero();
        let Some(face) = on
            .filter(|_| (from - at).dot(up) < LEVEL_TO && level != DVec3::ZERO)
            .and_then(|id| self.face_at(id, at, centre))
        else {
            return over;
        };
        let (square, squarer) = (-over.dot(face), -level.dot(face));
        if square < std::f64::consts::FRAC_1_SQRT_2 && squarer > square {
            level
        } else {
            over
        }
    }

    /// Which way the face of solid `id` looks where one at `from` sees `at` on it.
    fn face_at(&self, id: EntityId, at: DVec3, from: DVec3) -> Option<DVec3> {
        let (pos, turn) = self.piece_world_pose(id)?;
        let solid = self.solids.bodies.get(&id)?;
        let own = turn.conjugate();
        let way = own * (at - from).normalize_or_zero();
        let hit = solid.raycast(own * (at - pos) - way * 0.3, way, 0.6)?;
        Some(turn * hit.normal)
    }
}
