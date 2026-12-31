//! A cog put on a shaft and taken off it by a player's hands (ADR-0166).

use super::super::measured_gear_tests::{gear_part, mount_axle, staged_solid_at};
use super::super::tests::world;
use super::super::*;
use super::*;
use crate::play::cut_cog::{Bored, Drawn, EIGHT, THICK, TWELVE, cut_cog};
use creeer_net::message::Target;
use creeer_sim::solid::SolidBody;

/// A shaft that goes into a 25 mm hole (m).
const SHAFT: f64 = 0.012;

fn wait(w: &mut ServerWorld, ada: EntityId, n: u32) {
    for _ in 0..n {
        w.steer(ada, &AvatarInput::default());
        w.step();
    }
}

/// A player with `solid` in hand, a shaft before them (its middle there).
fn ada_with(solid: SolidBody) -> (ServerWorld, EntityId, EntityId, DVec3) {
    let mut w = world();
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 60);
    let me = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    let up = me.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let (id, _) = staged_solid_at(&mut w, solid, me + east * 0.7);
    let at = me + east * 0.9 + up * 0.3;
    mount_axle(&mut w, at, SHAFT);
    wait(&mut w, ada, 2);
    let rim = w.pose_of(id).expect("it").position + DVec3::X * 0.05 + DVec3::Z * 0.5 * THICK;
    grab(&mut w, ada, id, rim).expect("taken");
    (w, ada, id, at)
}

fn grab(w: &mut ServerWorld, ada: EntityId, id: EntityId, at: DVec3) -> Result<(), String> {
    #[allow(clippy::cast_precision_loss)]
    let seen = w.tick as f64;
    let body = Some(id);
    w.apply(&Command::Grab(Target { body, at, seen }), Some(ada))
}

/// The hands have brought it to `at`, turned `turn`.
fn brought(w: &mut ServerWorld, id: EntityId, at: DVec3, turn: DQuat) {
    let k = w.index(id).expect("it");
    let s = &mut w.world.bodies[k].structure;
    (s.position[0], s.orientation[0]) = (at, turn);
}

/// Let go a few millimetres and a degree off, it is on the shaft, true to it, and stays; the hands
/// are free. Taken hold of there it comes off, whole and heavy as before, and can go on again.
#[test]
fn a_cog_let_go_of_on_a_shaft_is_on_it_and_comes_off_taken_hold_of() {
    let (mut w, ada, id, at) = ada_with(cut_cog(&TWELVE, 1, Bored::Bites));
    let mass = w.mass_of(w.index(id).unwrap());
    let shapes = w.world.bodies[w.index(id).unwrap()].shapes.len();
    let askew = DQuat::from_axis_angle(DVec3::Y, 0.02);
    for on in [0.1, -0.2] {
        brought(&mut w, id, at + DVec3::new(0.003, -0.002, on), askew);
        w.apply(&Command::Drop, Some(ada)).expect("it goes on");
        assert_eq!(w.carried(ada), None, "still in hand");
        let gear = gear_part(&w).expect("on the shaft");
        assert_eq!(gear.measured_solid, Some(id));
        wait(&mut w, ada, 30);
        let pose = w.pose_of(id).expect("it");
        let off = pose.position - at - DVec3::Z * on;
        assert!(off.reject_from(DVec3::Z).length() < 1e-3, "{off} off");
        assert!(off.z.abs() < 2e-3, "{off} off along it");
        let lies = (pose.rotation * DVec3::Z).cross(DVec3::Z).length();
        assert!(lies < 2e-3, "{lies} rad askew");
        let rim = pose.position + pose.rotation * DVec3::new(0.05, 0.0, 0.5 * THICK);
        grab(&mut w, ada, id, rim).expect("taken off");
        assert_eq!(w.carried(ada), Some(id));
        assert!(gear_part(&w).is_none(), "on the shaft yet");
        let k = w.index(id).unwrap();
        assert!((w.mass_of(k) - mass).abs() < 1e-9);
        assert_eq!(w.world.bodies[k].shapes.len(), shapes, "its shape is back");
    }
}

/// What does not go on that shaft stays in the hands, and they are told why; beside it, or without
/// a hole, a thing is let go of as anywhere.
#[test]
fn what_does_not_go_on_stays_in_hand_and_what_is_beside_falls() {
    for (bore, why) in [(0.0105, "will not go on"), (0.02, "too loose")] {
        let cog = cut_cog(&Drawn { bore, ..EIGHT }, 1, Bored::Last);
        let (mut w, ada, id, at) = ada_with(cog);
        brought(&mut w, id, at, DQuat::IDENTITY);
        let told = w.apply(&Command::Drop, Some(ada)).expect_err("it went on");
        assert!(told.contains(why), "{told}");
        assert_eq!(w.carried(ada), Some(id), "dropped");
    }
    let whole = cut_cog(
        &Drawn {
            off: 0.05,
            ..TWELVE
        },
        1,
        Bored::Last,
    );
    let cog = cut_cog(&TWELVE, 1, Bored::Last);
    for (solid, off) in [(cog, DVec3::X * 0.03), (whole, DVec3::ZERO)] {
        let (mut w, ada, id, at) = ada_with(solid);
        brought(&mut w, id, at + off, DQuat::IDENTITY);
        w.apply(&Command::Drop, Some(ada)).expect("let go");
        assert!(w.carried(ada).is_none() && gear_part(&w).is_none());
    }
}

/// What stands fast is not taken in hand: a post of the stand came away, the shaft in it left
/// hanging in the air (2026-12-31).
#[test]
fn a_post_with_a_shaft_in_it_stays_where_it_stands() {
    let (mut w, site) = crate::play::one_board::cut_cog_world(crate::play::scenes::terrain());
    let stand = site.stand.clone().expect("the stand");
    let ada = w.avatar_of("ada");
    wait(&mut w, ada, 30);
    let i = w.index(ada).unwrap();
    let me = w.world.bodies[i].structure.position[0];
    for post in stand.posts {
        let k = w.index(post).expect("a post");
        let to = w.world.bodies[k].structure.position[0];
        let beside = to + (me - to).normalize() * 0.6;
        w.world.bodies[i].structure.position[0] = beside;
        let told = (w.take_hold(ada, (k, 0), to)).expect_err("taken away");
        assert!(told.contains("fast"), "{told}");
        assert_eq!(w.carried(ada), None);
    }
}

/// What it costs to look for the shaft as something is let go of (ms).
#[test]
fn letting_go_of_a_cog_costs_no_tick() {
    let cog = cut_cog(&TWELVE, 1, Bored::Bites);
    let began = std::time::Instant::now();
    for _ in 0..20 {
        assert!(std::hint::black_box(Hole::of(&cog)).is_some());
    }
    let ms = began.elapsed().as_secs_f64() * 50.0;
    println!("{ms:.3} ms, {} cells", cog.cells().len());
    assert!(ms < 2.0 || cfg!(debug_assertions), "{ms} ms to find a hole");
}
