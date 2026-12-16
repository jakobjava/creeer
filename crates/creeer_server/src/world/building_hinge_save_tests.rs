//! A hinge survives a save (G3, ADR-0128 task 4): the joint between two built bodies is a joint of
//! the world (`WRLD` writes every joint, whatever its kind, with its frames, range, friction,
//! damping and `collide`), and each body keeps its structure and solver; so a save taken with the
//! leaf swinging loads to the very same joint and the same swing after it, bit for bit.

use super::super::*;
use super::hinge_tests::{elements, hinged, swing_leaf};
use crate::world::tests::terrain;
use creeer_math::codec::Writer;
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_sim::save::Save;

/// The bytes a joint saves as (every field the save keeps).
fn joint_bytes(j: &Joint) -> Vec<u8> {
    let mut w = Writer::new();
    w.put(j);
    w.finish()
}

/// The hinge between the built bodies `ids` (the avatar's own joints are hinges too).
fn hinge_of<'a>(w: &'a ServerWorld, ids: &[EntityId; 2]) -> &'a Joint {
    let at = ids.map(|id| w.index(id).expect("there"));
    (w.world.joints().iter())
        .find(|j| {
            matches!(j.kind, JointKind::Hinge { .. })
                && j.b
                    .is_some_and(|b| at.contains(&j.a.0) && at.contains(&b.0))
        })
        .expect("a hinge")
}

/// Every position and orientation of body `id`, as bits.
fn bits(w: &ServerWorld, id: EntityId) -> Vec<u64> {
    let s = &w.world.bodies[w.index(id).expect("there")].structure;
    (s.position.iter())
        .flat_map(|p| p.to_array())
        .chain(s.orientation.iter().flat_map(|q| q.to_array()))
        .map(f64::to_bits)
        .collect()
}

/// The largest distance between body `id`'s nodes in worlds `x` and `y`.
fn apart(x: &ServerWorld, y: &ServerWorld, id: EntityId) -> f64 {
    let at = |w: &ServerWorld| {
        w.world.bodies[w.index(id).expect("there")]
            .structure
            .position
            .clone()
    };
    (at(x).iter().zip(at(y)))
        .map(|(p, q)| (*p - q).length())
        .fold(0.0, f64::max)
}

/// The hinge's turn (rad), as the joint measures it.
fn hinge_turn(w: &ServerWorld, ids: &[EntityId; 2]) -> f64 {
    let j = hinge_of(w, ids);
    let (a, b) = (j.a, j.b.expect("b"));
    let qa = w.world.bodies[a.0].structure.orientation[a.1] * j.frame_a;
    let qb = w.world.bodies[b.0].structure.orientation[b.1] * j.frame_b;
    let r = qa.conjugate() * qb;
    2.0 * creeer_math::det::atan2(r.x, r.w)
}

fn reload(w: &ServerWorld) -> ServerWorld {
    let bytes = w.to_save().to_bytes();
    ServerWorld::from_save(
        w.data.clone(),
        Save::from_bytes(&bytes).expect("reads"),
        terrain(),
    )
}

/// A leaf let go from a swing and saved while it hangs at ~0.94 rad (a joint friction of ~2 N·m
/// does not hold it: it is held for ~45 ticks, then slips): the loaded hinge is bit for bit the
/// one saved, the built records are sized to the elements, saving again gives the same bytes, and
/// both worlds then swing alike.
#[test]
fn a_hinge_saved_mid_swing_loads_and_swings_the_same() {
    let (mut w, ada, a, b, line, grip) = hinged();
    let ids = [a, b];
    swing_leaf(&mut w, ada, b, grip, line, (1.0, 240, 30));
    w.apply(&Command::Drop, Some(ada)).expect("let go");
    for _ in 0..10 {
        w.step();
    }
    assert!(
        hinge_turn(&w, &ids).abs() > 0.9,
        "the leaf hangs in mid-swing"
    );
    let saved = w.to_save().to_bytes();
    let mut loaded = reload(&w);
    assert_eq!(
        joint_bytes(hinge_of(&loaded, &ids)),
        joint_bytes(hinge_of(&w, &ids)),
        "the hinge is the one saved"
    );
    assert_eq!(
        loaded.to_save().to_bytes(),
        saved,
        "saving again: the same bytes"
    );
    for id in [a, b] {
        let n = elements(&loaded, id);
        assert_eq!(loaded.building.built[&id].woods.len(), n, "woods sized");
        assert_eq!(bits(&loaded, id), bits(&w, id), "the body is as it was");
    }
    // The solver's matrix is rebuilt at load, so the two worlds agree to the solver's tolerance
    // (~1e-5 m here), not to the bit (see `creeer_physics::world::save`). Past ~40 ticks the
    // leaf slips and falls (a break-away that is sensitive to that tolerance), so the
    // comparison is over the ticks before it.
    for _ in 0..40 {
        w.step();
        loaded.step();
        for id in [a, b] {
            let gap = apart(&loaded, &w, id);
            assert!(gap < 1e-4, "the swing goes on alike: {gap} m apart");
        }
        assert!((hinge_turn(&loaded, &ids) - hinge_turn(&w, &ids)).abs() < 1e-3);
    }
    assert_eq!((elements(&loaded, a), elements(&loaded, b)), (3, 3));
}
