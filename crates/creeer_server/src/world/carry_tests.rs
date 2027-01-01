//! A player carries what they reach in both hands and throws it (G1.4f): the hands bring it in
//! and hold it where people hold loads, it drops when it pulls harder than they hold up, a
//! throw sends it at the speed an overarm throw of its mass gets, the thrower pushed back.

use super::building_tests::{pole, wait as settle_wait};
use super::looks::Drawn;
use super::tests::world;
use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::Target;
use creeer_physics::world::shape::Shape;
use creeer_sim::carry;

/// A world with ada standing, a box of `mass` (kg, 0.4 m on a side) on the ground beside her,
/// her avatar, the box, and the way east.
fn ada_and_box(mass: f64) -> (ServerWorld, EntityId, EntityId, DVec3) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60, DVec3::ZERO);
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = character::plumb(&w.world, centre);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = w.ground_under(centre + east * 1.0) + up * 0.21;
    let mut body = Body::rigid(
        Shape::Box {
            half: DVec3::splat(0.2),
        },
        mass,
        at,
        DT,
    );
    body.structure.orientation[0] = crate::things::upright(at);
    body.friction = 0.6;
    let id = w.add_body(body, None);
    wait(&mut w, ada, 30, DVec3::ZERO);
    (w, ada, id, east)
}

fn wait(w: &mut ServerWorld, ada: EntityId, n: u32, walk: DVec3) {
    let input = AvatarInput {
        walk,
        ..AvatarInput::default()
    };
    for _ in 0..n {
        w.steer(ada, &input);
        w.step();
    }
}

/// The top of `id` as it is now.
fn top(w: &ServerWorld, id: EntityId) -> Target {
    let p = w.world.bodies[w.index(id).unwrap()].structure.position[0];
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    Target {
        body: Some(id),
        at: p + p.normalize() * 0.2,
        seen,
    }
}

fn at(w: &ServerWorld, id: EntityId) -> DVec3 {
    w.world.bodies[w.index(id).unwrap()].structure.position[0]
}

#[test]
fn a_box_is_brought_in_and_held_at_the_elbows_and_carried_along() {
    let (mut w, ada, id, east) = ada_and_box(20.0);
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    assert_eq!(w.carried(ada), Some(id));
    wait(&mut w, ada, 90, DVec3::ZERO);
    // Up off the ground, at the elbows' height (its top's middle where the hands hold it), at
    // least a forearm ahead, and clear of the body (none of it within the body).
    let centre = at(&w, ada);
    let up = character::plumb(&w.world, centre);
    let grabbed = at(&w, id) + up * 0.2;
    let held = carry::held(centre, up, DVec3::ZERO);
    assert!(
        (grabbed - held).dot(up).abs() < 0.03,
        "{} m off the elbows' height",
        (grabbed - held).dot(up)
    );
    let out = (grabbed - centre).reject_from(up).length();
    assert!(out > carry::forearm() - 0.03, "{out} m ahead");
    assert!(w.terrain.density(at(&w, id)) > 0.5, "off the ground");
    let (a, b) = (w.index(ada).unwrap(), w.index(id).unwrap());
    let into = (w.world.touching(b, 0.0).iter())
        .filter(|t| t.other.is_some_and(|o| o.0 == a))
        .map(|t| -t.gap)
        .fold(0.0, f64::max);
    assert!(into < 0.005, "{into} m into the body");
    // Walked east 3 s: carried along, still in hand.
    wait(&mut w, ada, 180, east * 1.2);
    assert_eq!(w.carried(ada), Some(id));
    assert!((at(&w, id) - at(&w, ada)).length() < 0.8);
    // Let go: it falls.
    w.apply(&Command::Drop, Some(ada)).unwrap();
    assert_eq!(w.carried(ada), None);
    assert!(
        w.world
            .joints()
            .iter()
            .all(|j| !j.joins(w.index(id).unwrap()))
    );
}
/// A load the hands cannot lift is held but stays down, and one set on what they hold sinks it:
/// neither is dropped for it (G2.10: held firmly, at the strength's limit it lags; G1.4f
/// dropped it). What two hands could not raise an end of is not taken.
#[test]
fn a_load_heavier_than_the_hands_hold_up_stays_down_and_is_not_dropped() {
    // 130 kg: more than twice the hands' 575 N: not taken.
    let (mut w, ada, id, _) = ada_and_box(130.0);
    let why = w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap_err();
    assert!(why.contains("too heavy"), "{why}");
    // 70 kg: more than the 58.6 kg a man lifts: held, it stays on the ground.
    let (mut w, ada, id, _) = ada_and_box(70.0);
    let (lay, up) = (at(&w, id), at(&w, id).normalize());
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    wait(&mut w, ada, 120, DVec3::ZERO);
    assert_eq!(w.carried(ada), Some(id), "held");
    assert!((at(&w, id) - lay).dot(up) < 0.05, "lifted");
    // 40 kg: held up.
    let (mut w, ada, id, _) = ada_and_box(40.0);
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    wait(&mut w, ada, 120, DVec3::ZERO);
    assert_eq!(w.carried(ada), Some(id), "held");
    let high = at(&w, id);
    assert!((high - lay).dot(up) > 0.3, "not lifted");
    // 30 kg more set on it: 70 kg in the hands, it sinks, still held.
    let mut more = Body::rigid(
        Shape::Box {
            half: DVec3::splat(0.2),
        },
        30.0,
        high + high.normalize() * 0.42,
        DT,
    );
    more.structure.orientation[0] = w.world.bodies[w.index(id).unwrap()].structure.orientation[0];
    w.add_body(more, None);
    wait(&mut w, ada, 60, DVec3::ZERO);
    assert_eq!(w.carried(ada), Some(id), "dropped");
    assert!((at(&w, id) - high).dot(up) < -0.05, "did not sink");
}

#[test]
fn a_throw_sends_it_as_an_overarm_throw_of_its_mass_and_pushes_back() {
    let (mut w, ada, id, east) = ada_and_box(5.0);
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    wait(&mut w, ada, 90, DVec3::ZERO);
    let (a, b) = (w.index(ada).unwrap(), w.index(id).unwrap());
    let before = (
        w.world.bodies[a].structure.velocity[0],
        w.world.bodies[b].structure.velocity[0],
    );
    let way = (east + at(&w, ada).normalize()).normalize();
    w.apply(&Command::Throw(way), Some(ada)).unwrap();
    assert_eq!(w.carried(ada), None);
    let after = (
        w.world.bodies[a].structure.velocity[0],
        w.world.bodies[b].structure.velocity[0],
    );
    // Its speed from the thrower, along the way: the law's for 5 kg (about 6.7 m/s).
    let relative = (after.1 - after.0).dot(way);
    let want = carry::throw_speed(5.0);
    assert!(
        (relative - want).abs() < 0.05 * want,
        "{relative} m/s against {want}"
    );
    // Momentum kept: what the box gained, the thrower lost.
    let gained = (after.1 - before.1) * 5.0;
    let lost = (after.0 - before.0) * character::MASS;
    assert!(
        (gained + lost).length() < 1e-6 * gained.length(),
        "{gained} and {lost}"
    );
}

#[test]
fn only_a_body_in_reach_is_grabbed_and_one_at_a_time() {
    let (mut w, ada, id, _) = ada_and_box(10.0);
    // The ground: nothing to hold. Another player: not carried.
    let ground = Target {
        body: None,
        ..top(&w, id)
    };
    assert!(w.apply(&Command::Grab(ground), Some(ada)).is_err());
    let bob = w.avatar_of("bob");
    let him = Target {
        body: Some(bob),
        at: at(&w, bob),
        ..top(&w, id)
    };
    assert!(w.apply(&Command::Grab(him), Some(ada)).is_err());
    // With the axe in hand (spawned as an item, W3-4): one hand is left, and the box is more
    // than that takes up (ADR-0170); the axe put down, the grab takes the box.
    super::tools_items_tests::steel_axe(&mut w, ada);
    let why = w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap_err();
    assert!(why.contains("one hand"), "{why}");
    w.apply(&Command::Drop, Some(ada)).unwrap();
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    let Drawn::Person { carries, .. } = w.drawn(w.index(ada).unwrap()) else {
        panic!("a person");
    };
    assert_eq!(carries.map(|c| c.load), Some(id));
    let why = w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap_err();
    assert!(why.contains("hands full"), "{why}");
    assert!(w.apply(&Command::Throw(DVec3::ZERO), Some(ada)).is_err());
}

#[test]
fn a_load_saved_in_hand_is_let_go_when_loaded() {
    let (mut w, ada, id, _) = ada_and_box(10.0);
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    wait(&mut w, ada, 30, DVec3::ZERO);
    let (a, b) = (w.index(ada).unwrap(), w.index(id).unwrap());
    assert!(w.world.passes(a, b), "held, it passes the body");
    let back = ServerWorld::from_save(w.data.clone(), w.to_save(), super::tests::terrain());
    assert_eq!(back.carried(ada), None);
    let (a, b) = (back.index(ada).unwrap(), back.index(id).unwrap());
    assert!(!back.world.passes(a, b), "let go, it meets the body again");
}

/// Walking off with loads up to the most the hands lift: none tips her over (her balance
/// holds: the hands give out first, over about 45 kg walking); 30 kg is carried along.
#[test]
fn the_hands_give_out_before_a_load_tips_the_body_over() {
    for mass in [30.0, 45.0, 55.0] {
        let (mut w, ada, id, east) = ada_and_box(mass);
        w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
        let mut fell = None;
        for t in 0..360 {
            let walking = if t >= 120 { east * 1.2 } else { DVec3::ZERO };
            wait(&mut w, ada, 1, walking);
            if w.people.get(&ada).is_some_and(people::Person::fallen) && fell.is_none() {
                fell = Some(t);
            }
        }
        let v = w.world.bodies[w.index(ada).unwrap()].structure.velocity[0].length();
        assert_eq!(fell, None, "{mass} kg tipped her over");
        if mass < 40.0 {
            assert_eq!(w.carried(ada), Some(id), "{mass} kg carried");
            assert!((v - 1.2).abs() < 0.05, "walking at {v} m/s");
        }
    }
}

/// Walking off as soon as it is taken, over where it lay: lifted and carried along, not
/// dropped (held from the world point instead, the body speeding up shook it out, G1.4f).
#[test]
fn walking_off_at_once_the_load_is_lifted_and_carried_along() {
    let (mut w, ada, id, east) = ada_and_box(15.0);
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    wait(&mut w, ada, 120, east * 1.2);
    assert_eq!(w.carried(ada), Some(id));
    assert!(w.terrain.density(at(&w, id)) > 0.5, "off the ground");
}

/// A nailed frame held by a node of its far pole: when the nail lets go and the frame
/// comes apart in the hands, the hands stay on that pole (renumbered in its piece),
/// instead of indexing the old structure's node in the piece (worst case: a panic).
#[test]
fn holding_a_frame_that_comes_apart_keeps_the_hands_on_its_piece() {
    let mut w = world();
    let ada = w.avatar_of("ada");
    settle_wait(&mut w, ada, 60);
    let me = at(&w, ada);
    let up = character::plumb(&w.world, me);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let ground = w.ground_under(me + east * 1.2);
    let below = w.add_item(pole(), ground + up * 0.03, true);
    let above = w.add_item(pole(), ground + up * 0.09, true);
    let i = w.index(above).expect("there");
    let s = &mut w.world.bodies[i].structure;
    s.orientation[0] = DQuat::from_axis_angle(up, std::f64::consts::FRAC_PI_2) * s.orientation[0];
    settle_wait(&mut w, ada, 90);
    let j = w.index(below).expect("there");
    let touch = (w.world.touching(w.index(above).expect("there"), 0.005))
        .into_iter()
        .find(|t| t.other.is_some_and(|(k, _)| k == j))
        .expect("they cross")
        .point;
    let nail = w
        .building
        .fasteners
        .iter()
        .find(|f| f.name == "nail_100")
        .expect("a nail")
        .clone();
    w.fasten(above, below, touch, &nail).expect("fastened");
    // Held by the structure's last node: a node of the far (second) pole, put in at the
    // crossing, whose index in its own piece after the split is far smaller.
    let (load, held, held_at) = {
        let i = w.index(above).expect("built");
        let s = &w.world.bodies[i].structure;
        let held = s.node_count() - 1;
        (i, held, s.position[held])
    };
    w.take_hold(ada, (load, held), held_at).expect("taken");
    assert_eq!(w.carried(ada), Some(above));
    // The nail lets go: pieces and the held node's place in its piece.
    let (body, joint) = {
        let i = w.index(above).expect("built");
        let s = &w.world.bodies[i].structure;
        let joint = (0..s.element_count())
            .find(|&e| s.joint_ends(e).is_some())
            .expect("a joint");
        (i, joint)
    };
    let body_ref = &mut w.world.bodies[body];
    body_ref.structure.sever(joint);
    body_ref.solver.refactor(&body_ref.structure);
    body_ref.wake();
    let (piece, local) = {
        let s = &w.world.bodies[body].structure;
        let pieces = s.pieces();
        let (k, l) = pieces
            .iter()
            .enumerate()
            .find_map(|(k, p)| p.iter().position(|&n| n == held).map(|l| (k, l)))
            .expect("the held node in a piece");
        assert_eq!(k, 1, "the held node is on the far pole: {pieces:?}");
        (k, l)
    };
    let _ = piece;
    // Two steps: the first comes apart, the second would grip the stale node.
    settle_wait(&mut w, ada, 2);
    let carried = w.carried(ada).expect("still held, on its piece");
    assert_ne!(carried, above, "the far pole is its own entity now");
    let c = w.carrying.get(&ada).expect("carrying");
    assert_eq!(c.node, local, "the hands on the renumbered held node");
    // Clients were told follows the piece at once: the told grip names its load in the
    // piece's node 0 frame, not the frame as it was (else they draw the hands on the
    // other piece until the grip moves enough to be told again).
    let told = w.told_grip(ada).expect("told of the grip");
    assert_eq!(
        told.load, carried,
        "clients told of the piece the hands now hold, not the frame as it was"
    );
    let i = w.index(carried).expect("its piece");
    let now = w.world.bodies[i].structure.position[local];
    assert!(
        (now - held_at).length() < 0.1,
        "the hands' node is the held node, where it was: {now} vs {held_at}"
    );
    // And the hands go on holding its piece as they lift and settle it.
    settle_wait(&mut w, ada, 30);
    assert_eq!(w.carried(ada), Some(carried), "still held");
    assert_eq!(
        w.carrying.get(&ada).expect("carrying").node,
        local,
        "still on the same node"
    );
}

#[test]
fn the_sandboxs_box_is_one_to_carry() {
    let (mut w, ada, _, east) = ada_and_box(10.0);
    let centre = at(&w, ada);
    let ground = w.ground_under(centre - east * 1.0);
    w.apply(&Command::Box(ground + ground.normalize() * 0.3), Some(ada))
        .unwrap();
    let id = *w.ids().last().unwrap();
    wait(&mut w, ada, 60, DVec3::ZERO);
    w.apply(&Command::Grab(top(&w, id)), Some(ada)).unwrap();
    wait(&mut w, ada, 90, DVec3::ZERO);
    assert_eq!(w.carried(ada), Some(id));
}
