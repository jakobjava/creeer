//! A made thing with a hole, let go of on a shaft, is on it; and taken hold of there it comes off
//! (ADR-0166). What it is there is measured from its matter (`measured_gear.rs`).

use super::ServerWorld;
use super::reach::Reached;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_sim::mech_world::{Hole, MechKind};

/// A shaft goes through a hole whose middle is no farther off it (m), no more askew (rad).
const BESIDE: f64 = 0.01;
const ASKEW: f64 = 0.1;

impl ServerWorld {
    /// Avatar `by` lets go of what it holds: on a shaft that goes through the hole in it, there. What
    /// does not go on that shaft stays in the hands, and they are told why.
    pub(super) fn lets_go(&mut self, by: EntityId) -> Result<(), String> {
        if let Some(id) = self.carried(by)
            && let Some((axle, along)) = self.threaded(id)
        {
            self.mount_measured_gear(axle, id, along, Some(by))?;
        }
        self.let_go(by);
        Ok(())
    }

    /// The shaft that goes through the hole of solid `id`, and how far along it that is (m).
    fn threaded(&mut self, id: EntityId) -> Option<(u32, f64)> {
        if self.mech.world.is_empty() || self.mech.mounted_solids.contains_key(&id) {
            return None;
        }
        let near = |p: &creeer_sim::mech_world::MechPart| matches!(p.kind, MechKind::Axle { .. });
        self.mech.world.parts().find(|p| near(p))?;
        let solid = self.solids.bodies.get(&id)?;
        let hole = Hole::of(solid)?;
        let own = solid.mass_properties().1;
        let s = &self.world.bodies[self.index(id)?].structure;
        let (at, turn) = (s.position[0], s.orientation[0]);
        // (Along it where its own middle is.)
        let middle = hole.middle + hole.axis * (own - hole.middle).dot(hole.axis);
        let (middle, axis) = (at + turn * middle, turn * hole.axis);
        self.refresh_mech_poses();
        self.mech.world.parts().find_map(|p| {
            let MechKind::Axle { length, .. } = p.kind else {
                return None;
            };
            let on = (middle - p.world_pos).dot(p.world_axis);
            let beside = (middle - p.world_pos - p.world_axis * on).length();
            let goes = beside < BESIDE
                && axis.cross(p.world_axis).length() < ASKEW
                && on.abs() < 0.5 * length;
            goes.then_some((p.id, on))
        })
    }

    /// The way of the hole in solid `id` that goes along `along` (both in its frame), or that way
    /// itself where there is none so.
    pub(super) fn bored_along(&self, id: EntityId, along: DVec3) -> DVec3 {
        (self.solids.bodies.get(&id).and_then(Hole::of))
            .map(|h| h.axis * h.axis.dot(along).signum())
            .filter(|a| a.cross(along).length() < ASKEW)
            .unwrap_or(along)
    }

    /// `id` is to be taken: off the shaft it is on.
    pub(super) fn shaft_lets_go(&mut self, id: EntityId) {
        if let Some(part) = self.mech.mounted_solids.get(&id).copied() {
            self.unmount_measured(part);
            self.in_other_hands.push(id);
        }
    }

    /// Whether a shaft runs in solid `id`, which is not itself on it: pulled out with it, a post left
    /// the shaft hanging in the air.
    pub(super) fn bears_a_shaft(&self, id: EntityId) -> bool {
        let (Some(solid), Some(i)) = (self.solids.bodies.get(&id), self.index(id)) else {
            return false;
        };
        if self.mech.mounted_solids.contains_key(&id) {
            return false;
        }
        let Some((lo, hi)) = solid.bounds() else {
            return false;
        };
        let s = &self.world.bodies[i].structure;
        let into = s.orientation[0].conjugate();
        self.mech.world.parts().any(|p| {
            let MechKind::Axle { length, .. } = p.kind else {
                return false;
            };
            let (at, way) = (into * (p.world_pos - s.position[0]), into * p.world_axis);
            // (How far along it is between each two sides of the box about it.)
            let (mut from, mut to) = (-0.5 * length, 0.5 * length);
            for k in 0..3 {
                if way[k].abs() < 1e-9 {
                    if at[k] < lo[k] || at[k] > hi[k] {
                        return false;
                    }
                    continue;
                }
                let (a, b) = ((lo[k] - at[k]) / way[k], (hi[k] - at[k]) / way[k]);
                (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
            }
            from < to
        })
    }

    /// The point `at` on `id` as it stood at `then`, if it is on a shaft: there it has no shape of its
    /// own (the shaft holds it), and is felt by its matter.
    pub(super) fn on_mounted(
        &self,
        id: EntityId,
        at: DVec3,
        then: (DVec3, DQuat),
        near: f64,
    ) -> Option<Reached> {
        self.mech.mounted_solids.get(&id)?;
        let on = self.on_compound_surface(id, then.0, then.1, at, near);
        let index = self.index(id).filter(|_| on)?;
        let s = &self.world.bodies[index].structure;
        let own = then.1.conjugate() * (at - then.0);
        Some(Reached {
            body: Some((index, 0)),
            point: s.position[0] + s.orientation[0] * own,
        })
    }
}

#[cfg(test)]
#[path = "on_shaft_tests.rs"]
mod tests;
