//! A vessel set down on a heap of loose matter (ADR-0169): lumps give under what is pushed in among
//! them, and a hand sets a full pot level. So aimed at the heap's slope it comes to stand by the rim
//! of the heap's level top, all of its bottom on it. (Laid along the slope it leant, or rolled
//! to the foot of the heap and was empty; 2026-12-31.)

use super::super::place::support;
use super::Connection;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;

impl Connection {
    /// Where on the level top of heap `on` a vessel `load` turned `turn` is set, `at` of the heap
    /// being aimed at; none if that is no heap or it no vessel, or it stands level where it is aimed.
    pub(super) fn level_on_heap(
        &self,
        (load, turn): (EntityId, DQuat),
        on: Option<EntityId>,
        at: DVec3,
    ) -> Option<DVec3> {
        let on = on.filter(|id| self.items.get(id).is_some_and(|l| l.grain > 0.0))?;
        self.items.get(&load)?.hollow.as_ref()?;
        let heap = *self.poses().get(&on)?;
        let corners = self.corners(on)?;
        let high = corners.iter().fold(f64::MIN, |a, c| a.max(c.y));
        let top = (corners.iter().filter(|c| high - c.y < 1e-4))
            .map(|c| creeer_math::det::hypot(c.x, c.z))
            .fold(0.0, f64::max);
        let up = heap.orientation * DVec3::Y;
        let off = (at - heap.position).reject_from(up);
        let out = off.normalize_or_zero();
        let half = support(&self.corners(load)?, turn, out);
        let most = (top - half).max(0.0);
        (off.length() > most).then(|| heap.position + up * high + out * most)
    }
}
