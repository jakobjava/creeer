//! What lies on something the prediction does not have (a cut solid, a structure, a body too far
//! down its list) stays where the server has it. (Charcoal on a hearth of clay slabs sank through
//! them and rose again on screen as the player moved; 2026-12-31, ADR-0169.)

use creeer_net::entity::EntityId;
use creeer_net::quant::BodyState;
use creeer_net::snapshot::Snapshot;
use creeer_physics::structure::Support;
use creeer_physics::world::World;

/// So near to what bears it a body lies on it (m): what a snapshot rounds off, and the slack a
/// contact rests with.
const LIES: f64 = 4.0e-3;

/// Slower than this (m/s, rad/s) it lies there, asleep or shaken awake by a blow close by.
const STILL: f64 = 0.05;

fn lies(state: &BodyState) -> bool {
    state.asleep || (state.velocity().length() < STILL && state.spin().length() < STILL)
}

/// Holds fast those of the bodies `ids` (bodies 1.. of `world`) that lie still in `snapshot` with
/// nothing in `world` under them.
pub(super) fn hold_up(world: &mut World, snapshot: &Snapshot, ids: &[EntityId]) {
    let unborne: Vec<usize> = (ids.iter().zip(1..))
        .filter(|(id, _)| snapshot.states.get(id).is_some_and(lies))
        .map(|(_, index)| index)
        .filter(|&index| {
            let up = world.bodies[index].structure.position[0].normalize_or_zero();
            !(world.touching(index, LIES).iter()).any(|t| t.normal.dot(up) > 0.5)
        })
        .collect();
    for index in unborne {
        world.bodies[index]
            .structure
            .set_support(0, Support::Clamped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_math::glam::{DQuat, DVec3};
    use creeer_physics::world::Body;
    use creeer_physics::world::shape::Shape;
    use std::collections::BTreeMap;

    /// A block lying on nothing the client knows stays there; one on a slab it knows is as free
    /// as it was, and so is one on its way down.
    #[test]
    fn what_lies_on_what_is_not_there_does_not_fall() {
        let at = DVec3::new(0.0, 6_370_000.0, 0.0);
        let dt = crate::world::DT;
        let block = |half: DVec3, off: DVec3| Body::rigid(Shape::Box { half }, 1.0, at + off, dt);
        let small = DVec3::splat(0.05);
        let mut world = World::new(dt);
        for (half, off) in [
            (small, DVec3::new(9.0, 0.0, 0.0)), // (the avatar's place)
            (DVec3::new(0.5, 0.05, 0.5), DVec3::ZERO),
            (small, DVec3::new(0.0, 0.1, 0.0)),
            (small, DVec3::new(2.0, 0.1, 0.0)),
            (small, DVec3::new(3.0, 0.1, 0.0)),
        ] {
            world.add_copy(block(half, off));
        }
        let ids: Vec<EntityId> = (1..5).map(EntityId).collect();
        let states: BTreeMap<_, _> = (ids.iter())
            .map(|id| {
                let falls = DVec3::Y * if *id == EntityId(4) { -0.5 } else { 0.0 };
                let state = BodyState::new(at, DQuat::IDENTITY, (falls, DVec3::ZERO), false);
                (*id, state)
            })
            .collect();
        let snapshot = Snapshot {
            tick: 1,
            last_input: 0,
            states,
            stale: Vec::new(),
        };
        hold_up(&mut world, &snapshot, &ids);
        let held = |k: usize| world.bodies[k].structure.is_anchored();
        // (The slab itself lies on nothing here.)
        assert_eq!(
            [held(1), held(2), held(3), held(4)],
            [true, false, true, false]
        );
    }
}
