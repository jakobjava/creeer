//! Hinges by the player's commands alone (G3, ADR-0070 task 3): two planks laid flush, side by
//! side, fastened with a hinge stay two bodies with one hinge joint, rest without drift, and a
//! pushed leaf turns about its strip until its face meets the other plank (not yet tested: see
//! AGENT_REPORT.md).

use super::super::building_tests::{centre, fasten, wait};
use super::super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_physics::world::joint::Kind as JointKind;
use creeer_sim::items::{Form, Item, Piece};

/// A spruce plank of 1.2 × 0.15 × 0.03 m lying flat on the ground, long axis east.
fn plank() -> Item {
    Item::Piece(
        Piece::solid(
            "spruce_green",
            800.0,
            Form::Block {
                size: DVec3::new(1.2, 0.15, 0.03),
            },
        ),
        Vec::new(),
    )
}

/// Ada, and two planks lying flat side by side (the second north of the first, faces flush),
/// settled: their ids and the point where they touch along their strip.
fn two_planks() -> (ServerWorld, EntityId, EntityId, EntityId, DVec3) {
    let mut w = world();
    w.creative = true;
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let me = centre(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let north = up.cross(east);
    let ground = w.ground_under(me + east * 1.2);
    let lie = DQuat::from_mat3(&DMat3::from_cols(east, north, up));
    let a = w.add_item(plank(), ground + up * 0.016, true);
    let b = w.add_item(plank(), ground + up * 0.016 + north * 0.15, true);
    for id in [a, b] {
        let i = w.index(id).expect("there");
        w.world.bodies[i].structure.orientation[0] = lie;
    }
    wait(&mut w, ada, 120);
    let point = centre(&w, a) + north * 0.075;
    (w, ada, a, b, point)
}

fn hinges(w: &ServerWorld) -> usize {
    (w.world.joints().iter())
        .filter(|j| matches!(j.kind, JointKind::Hinge { .. }))
        .count()
}

/// Two planks fastened by a hinge stay two bodies, joined by exactly one hinge joint.
#[test]
fn two_planks_hinged_stay_two_bodies_with_one_joint() {
    let (mut w, ada, a, b, at) = two_planks();
    let bodies = w.world.bodies.len();
    fasten(&mut w, ada, b, at, "bast_hinge").expect("begins");
    wait(&mut w, ada, 1300);
    assert!(
        w.take_notes().iter().any(|(_, n)| n.contains("fastened")),
        "the hinge was made"
    );
    assert_eq!(w.world.bodies.len(), bodies, "no body merged into another");
    assert!(w.index(a).is_some() && w.index(b).is_some(), "both stand");
    assert_eq!(hinges(&w), 1, "exactly one hinge joint");
    let j = (w.world.joints().iter())
        .find(|j| matches!(j.kind, JointKind::Hinge { .. }))
        .expect("the hinge");
    assert!(j.b.is_some(), "joins two bodies, not the world");
}

/// Where body `id` is: the mean of its nodes (a made structure's node 0 is one end of it, not
/// its middle).
fn middle(w: &ServerWorld, id: EntityId) -> DVec3 {
    let s = &w.world.bodies[w.index(id).expect("there")].structure;
    s.position.iter().copied().sum::<DVec3>() / s.node_count() as f64
}

/// A resting hinged pair does not drift: after it is made and settles, no body moves more than
/// a millimetre in ten seconds.
#[test]
fn a_resting_hinged_pair_does_not_drift() {
    let (mut w, ada, a, b, at) = two_planks();
    fasten(&mut w, ada, b, at, "bast_hinge").expect("begins");
    wait(&mut w, ada, 1300);
    let (ma, mb) = (middle(&w, a), middle(&w, b));
    wait(&mut w, ada, 600);
    let (da, db) = ((middle(&w, a) - ma).length(), (middle(&w, b) - mb).length());
    assert!(da < 1e-3, "a drifted {da} m in ten seconds");
    assert!(db < 1e-3, "b drifted {db} m in ten seconds");
}
