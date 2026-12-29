//! Hinges by the player's commands alone (G3, ADR-0070 task 3): two planks laid flush, side by
//! side, fastened with a hinge stay two bodies with one hinge joint, rest without drift, and a
//! leaf the hands bring round its strip follows, stops at the range from its faces, and let go
//! comes to rest. (The hands hold the turn the player steers: a held leaf turns only as the
//! player turns it, see AGENT_REPORT.md.)

use super::super::building_tests::{centre, fasten, wait};
use super::super::tests::world;
use super::*;
use creeer_math::glam::{DMat3, DQuat};
use creeer_net::message::Target;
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

pub(super) fn hinges(w: &ServerWorld) -> usize {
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

/// Ada grabs leaf `b` at `grip` (world), then her hands bring it round the line (`at`, `axis`) as a
/// player turns a thing about an edge: its grip along the arc and its turn with it, to `angle`
/// (rad) over `ticks`, and hold it there for `hold` more.
pub(super) fn swing_leaf(
    w: &mut ServerWorld,
    ada: EntityId,
    b: EntityId,
    grip: DVec3,
    (at, axis): (DVec3, DVec3),
    (angle, ticks, hold): (f64, u32, u32),
) {
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let target = Target {
        body: Some(b),
        at: grip,
        seen,
    };
    w.apply(&Command::Grab(target), Some(ada)).expect("grab");
    let c = w.carrying.get(&ada).expect("holds");
    let node = c.node;
    let s = &w.world.bodies[w.index(b).expect("b")].structure;
    let (p0, q0) = (s.position[node], s.orientation[node]);
    for t in 0..ticks + hold {
        let r = DQuat::from_axis_angle(axis, angle * f64::from(t.min(ticks)) / f64::from(ticks));
        let want = at + r * (p0 - at);
        w.steer(
            ada,
            &AvatarInput {
                hold: Some(creeer_net::message::Hold {
                    offset: want - centre(w, ada),
                    turn: r * q0,
                    steady: false,
                    lays: false,
                }),
                facing: DVec3::ZERO,
                ..AvatarInput::default()
            },
        );
        w.step();
    }
}

/// The hinge's turn now (rad, about its axis; the joint's own measure).
fn turn(w: &ServerWorld) -> f64 {
    let j = (w.world.joints().iter())
        .find(|j| matches!(j.kind, JointKind::Hinge { .. }))
        .expect("hinge");
    let (a, b) = (j.a, j.b.expect("b"));
    let qa = w.world.bodies[a.0].structure.orientation[a.1] * j.frame_a;
    let qb = w.world.bodies[b.0].structure.orientation[b.1] * j.frame_b;
    let r = qa.conjugate() * qb;
    2.0 * creeer_math::det::atan2(r.x, r.w)
}

/// Elements of body `id`'s structure.
pub(super) fn elements(w: &ServerWorld, id: EntityId) -> usize {
    w.world.bodies[w.index(id).expect("there")]
        .structure
        .element_count()
}

/// A hinged pair, settled: the world, Ada, both ids, the hinge's point, its axis (turned so the
/// leaf's far edge rises with a positive turn) and the point on the leaf's far edge to grip.
pub(super) fn hinged() -> (
    ServerWorld,
    EntityId,
    EntityId,
    EntityId,
    (DVec3, DVec3),
    DVec3,
) {
    let (mut w, ada, a, b, at) = two_planks();
    fasten(&mut w, ada, b, at, "bast_hinge").expect("begins");
    wait(&mut w, ada, 1300);
    let (ma, mb) = (middle(&w, a), middle(&w, b));
    let out = (mb - ma).normalize();
    let up = character::plumb(&w.world, mb);
    let j = (w.world.joints().iter())
        .find(|j| matches!(j.kind, JointKind::Hinge { .. }))
        .expect("the hinge");
    let sa = &w.world.bodies[j.a.0].structure;
    let mut axis = sa.orientation[j.a.1] * j.frame_a * DVec3::X;
    if axis.cross(out).dot(up) < 0.0 {
        axis = -axis;
    }
    w.take_notes();
    (w, ada, a, b, (at, axis), mb + out * 0.07)
}

/// How far body `id`'s middle is from the line through `at` along `axis`.
fn off_line(w: &ServerWorld, id: EntityId, (at, axis): (DVec3, DVec3)) -> f64 {
    let d = middle(w, id) - at;
    (d - axis * d.dot(axis)).length()
}

/// The hands bring the leaf round the derived axis (as a player turns a thing about its edge):
/// it follows, a stays put, the leaf keeps its distance from the axis (it turns about it), and
/// nothing breaks.
#[test]
fn a_held_leaf_swings_about_the_derived_axis() {
    let (mut w, ada, a, b, line, grip) = hinged();
    let (ma, ra) = (middle(&w, a), off_line(&w, b, line));
    swing_leaf(&mut w, ada, b, grip, line, (1.2, 240, 120));
    let t = turn(&w).abs();
    eprintln!(
        "swing: turn {t:.4} a moved {:.5} m, radius change {:.5} m",
        (middle(&w, a) - ma).length(),
        off_line(&w, b, line) - ra
    );
    assert!(t > 1.1, "the leaf swung to {t} rad of 1.2");
    assert!(
        (middle(&w, a) - ma).length() < 5e-3,
        "the other plank stayed"
    );
    assert!(
        (off_line(&w, b, line) - ra).abs() < 5e-3,
        "the leaf turns about the axis"
    );
    assert_eq!(
        (elements(&w, a), elements(&w, b)),
        (3, 3),
        "no member broke"
    );
    assert!(w.take_notes().iter().all(|(_, n)| !n.contains("broke")));
}

/// Hands that pull on past the faces' range do not carry the leaf past it, nor break it.
#[test]
fn a_held_leaf_stops_at_the_range() {
    let (mut w, ada, a, b, line, grip) = hinged();
    let high = match (w.world.joints().iter())
        .find(|j| matches!(j.kind, JointKind::Hinge { .. }))
        .map(|j| j.kind)
    {
        Some(JointKind::Hinge {
            range: Some((lo, hi)),
        }) => hi.max(-lo),
        other => panic!("no range: {other:?}"),
    };
    swing_leaf(&mut w, ada, b, grip, line, (high + 0.4, 360, 120));
    let t = turn(&w).abs();
    eprintln!("range {high:.4}, turn {t:.4}");
    assert!(t <= high + 0.05, "turned {t} past the range {high}");
    assert_eq!(
        (elements(&w, a), elements(&w, b)),
        (3, 3),
        "no member broke"
    );
}

/// Let go of a leaf held up, it falls back and comes to rest without drift.
#[test]
fn a_released_leaf_comes_to_rest() {
    let (mut w, ada, a, b, line, grip) = hinged();
    swing_leaf(&mut w, ada, b, grip, line, (1.0, 240, 60));
    w.apply(&Command::Drop, Some(ada)).expect("let go");
    wait(&mut w, ada, 900);
    let (ma, mb) = (middle(&w, a), middle(&w, b));
    wait(&mut w, ada, 600);
    let (da, db) = ((middle(&w, a) - ma).length(), (middle(&w, b) - mb).length());
    eprintln!("rest: turn {:.4}, drift a {da:.6} b {db:.6}", turn(&w));
    assert!(
        da < 1e-3 && db < 1e-3,
        "drift a {da} b {db} m in ten seconds"
    );
    assert_eq!(
        (elements(&w, a), elements(&w, b)),
        (3, 3),
        "no member broke"
    );
    assert!(w.take_notes().iter().all(|(_, n)| !n.contains("broke")));
}

/// Both hinged leaves carry physical part solids (the chamber detector's first
/// step): the detector's own board measure, read straight off each leaf's real
/// part solid, gives local dimensions that match the planks they came from.
/// No board is registered and nothing is fabricated: the leaves are only asked
/// to be measurable matter.
#[test]
fn hinged_board_geometry() {
    let (w, _ada, a, b, _, _) = hinged();
    let size = match plank() {
        Item::Piece(p, _) => match &p.form {
            Form::Block { size } => *size,
            _ => panic!("the fixture plank is a block"),
        },
        _ => panic!("the fixture plank is a piece"),
    };
    let mut dims = [size.x, size.y, size.z];
    dims.sort_by(|x, y| y.total_cmp(x));
    let (want_len, want_wid, want_thi) = (dims[0], dims[1], dims[2]);
    for id in [a, b] {
        let parts = w
            .building
            .part_solids
            .get(&id)
            .expect("the hinged leaf has part solids");
        assert!(!parts.is_empty(), "leaf {id:?} has a physical part solid");
        for part in parts {
            let m = creeer_sim::chamber::form::measure_board(&part.solid)
                .expect("the leaf's part solid measures as a board");
            assert!(
                (m.board_length_m - want_len).abs() < 1e-6,
                "leaf {id:?} board length {:.6} m, plank {want_len} m",
                m.board_length_m
            );
            assert!(
                (m.thickness_m - want_thi).abs() < 1e-6,
                "leaf {id:?} thickness {:.6} m, plank {want_thi} m",
                m.thickness_m
            );
            assert_eq!(m.stations.len(), 5, "five outline stations");
            for s in &m.stations {
                assert!(
                    (s.width_m - want_wid).abs() < 1e-6,
                    "leaf {id:?} station width {:.6} m, plank {want_wid} m",
                    s.width_m
                );
            }
        }
    }
}

#[path = "building_hinge_tests2.rs"]
mod tests2;
