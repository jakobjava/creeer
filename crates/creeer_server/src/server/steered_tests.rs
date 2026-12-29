//! The player's own load steered over a slow and lossy link (G2.10, ADR-0036): drawn moving
//! the frame the hold changes, gliding there at the hands' speed, and where the server has it
//! once its hands have brought it there, with no jump between; pushed into the ground (blocked),
//! drawn in it no longer than the round trip and their glide take.

use super::Game;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::link::Conditions;
use creeer_net::message::{Command, Hold, Target};
use creeer_sim::character;
use std::time::Duration;

const TICK: f64 = 1.0 / 60.0;

/// Ada over the slow link of the reach tests (100 ms each way, 30 ms jitter, 5 % lost) holding
/// a 12 kg box she took from the ground, steering it where it is drawn: the game, her avatar,
/// the box, the hold, the up and the way east.
fn holding() -> (Game, EntityId, EntityId, Hold, DVec3, DVec3) {
    let mut game = Game::new(crate::world::tests::world());
    let link = Conditions {
        latency: Duration::from_millis(100),
        jitter: Duration::from_millis(30),
        loss: 0.05,
    };
    game.join("ada", Some(link));
    game.run(120, super::still);
    let centre = game.avatar(0);
    let up = character::plumb(&game.server.world.world, centre);
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = game.server.world.ground_under(centre + east * 1.0) + up * 0.21;
    let shape = creeer_physics::world::shape::Shape::Box {
        half: DVec3::splat(0.2),
    };
    let mut body = creeer_physics::world::Body::rigid(shape, 12.0, at, crate::world::DT);
    body.friction = 0.6;
    let id = game.server.world.add_body(body, None);
    game.run(30, super::still);
    let client = &mut game.clients[0].0;
    let drawn = client.poses()[&id].position;
    let aimed = client.aim(drawn + up * 3.0, -up, 5.0).expect("the box");
    client.command(Command::Grab(Target {
        body: aimed.body,
        at: aimed.point,
        seen: aimed.seen,
    }));
    game.run(120, super::still);
    let ada = game.clients[0].0.welcome.as_ref().expect("joined").avatar;
    assert_eq!(game.server.world.carried(ada), Some(id));
    // Steered from where it is drawn (as `holding.rs` takes it), until it rests there.
    let hold = steered_from(&game, ada, id);
    game.clients[0].0.set_hold(Some(hold));
    game.run(120, super::still);
    (game, ada, id, hold, up, east)
}

/// The hold where ada's client draws the box now.
fn steered_from(game: &Game, ada: EntityId, id: EntityId) -> Hold {
    let poses = game.clients[0].0.poses();
    Hold {
        offset: poses[&id].position - poses[&ada].position,
        turn: poses[&id].orientation,
        steady: false,
        lays: false,
    }
}

/// The box as ada's client draws it: from her avatar, and turned.
fn drawn(game: &Game, ada: EntityId, id: EntityId) -> (DVec3, DQuat) {
    let poses = game.clients[0].0.poses();
    (
        poses[&id].position - poses[&ada].position,
        poses[&id].orientation,
    )
}

#[test]
fn the_own_load_answers_the_hold_within_a_frame_and_comes_to_the_servers() {
    let (mut game, ada, id, hold, up, east) = holding();
    let (before, turned) = drawn(&game, ada, id);
    // Steered 15 cm east and 10 cm up, turned 0.3 rad about the up.
    let moved = east * 0.15 + up * 0.1;
    let turn = DQuat::from_axis_angle(up, 0.3);
    let steered = Hold {
        offset: hold.offset + moved,
        turn: (turn * hold.turn).normalize(),
        ..hold
    };
    game.clients[0].0.set_hold(Some(steered));
    game.run(1, super::still);
    let (first, _) = drawn(&game, ada, id);
    let started = (first - before).dot(moved.normalize());
    // Then: there at the hands' speed (and turned), the server's shown a round trip on (when its
    // own pose, the drawn less the correction, first moves 1 cm).
    let (mut late, mut jump, mut there, mut ticks) = (None, 0.0_f64, None, 1);
    let mut last = first;
    while ticks < 150 {
        game.run(1, super::still);
        ticks += 1;
        let (now, now_turn) = drawn(&game, ada, id);
        let (by, _) = game.clients[0].0.steered_by();
        let server = now - by;
        if late.is_none() && (server - before).length() > 0.01 {
            late = Some(ticks);
        }
        let turned_by = (now_turn * turned.conjugate()).angle_between(DQuat::IDENTITY);
        if there.is_none()
            && (now - (before + moved)).length() < 0.002
            && (turned_by - 0.3).abs() < 0.002
        {
            there = Some(ticks);
        }
        jump = jump.max((now - last).length());
        last = now;
    }
    let (by, by_turn) = game.clients[0].0.steered_by();
    println!(
        "steered {:.0} mm and 0.3 rad: drawn moving {:.1} mm in the first frame, there in {:.0} \
         ms; the server's shown {:.0} ms on; a frame moved {:.1} mm at most; at 2.5 s the \
         correction {:.2} mm, {:.4} rad",
        moved.length() * 1e3,
        started * 1e3,
        f64::from(there.unwrap_or(0)) * TICK * 1e3,
        f64::from(late.unwrap_or(0)) * TICK * 1e3,
        jump * 1e3,
        by.length() * 1e3,
        by_turn
    );
    // Answering in the first frame, at the hands' braking-profile speed for this move
    // (√(2·brake·dist) ≈ 2.1 m/s at 18 cm, under the STEERED_FASTEST cap): the steps the
    // law itself takes, and the time the profile takes (√(2·dist/brake)).
    let profile = (2.0 * creeer_sim::carry::STEERED_BRAKE * moved.length()).sqrt();
    let step = profile.min(creeer_sim::carry::STEERED_FASTEST) * TICK;
    assert!(started > 0.8 * step, "{started} m against {step}");
    let glide = (2.0 * moved.length() / creeer_sim::carry::STEERED_BRAKE).sqrt();
    assert!(
        there.is_some_and(|t| f64::from(t) * TICK < glide + 4.0 * TICK),
        "there at {there:?}"
    );
    assert!(
        late.is_some_and(|t| t > 6),
        "the server's shown at once: {late:?}"
    );
    // Converged on the server's, and never faster than the hands on the way: one
    // profile step a frame (measured 31.2 mm against the 34.7 mm step on 2026-12-10 —
    // the display tether is continuous, so the drawn load never outruns the law).
    assert!(by.length() < 1e-3 && by_turn < 1e-3, "{by} {by_turn}");
    assert!(jump < step + 0.005, "a jump of {jump} m");
}

#[test]
fn a_load_pushed_into_the_ground_is_drawn_stopped_at_the_surface_the_frame_it_is_aimed_there() {
    let (mut game, ada, id, hold, up, _) = holding();
    // Set down on the ground before her (the hands bring it there), then pushed 15 cm into it.
    let box_at = |game: &Game| {
        let w = &game.server.world;
        w.world.bodies[w.index(id).expect("there")]
            .structure
            .position[0]
    };
    let ground = game.server.world.ground_under(box_at(&game));
    let down = (box_at(&game) - ground).dot(up) - 0.2;
    let set = Hold {
        offset: hold.offset - up * down,
        ..hold
    };
    game.clients[0].0.set_hold(Some(set));
    game.run(180, super::still);
    let rest = steered_from(&game, ada, id);
    game.clients[0].0.set_hold(Some(Hold {
        offset: rest.offset - up * 0.15,
        ..rest
    }));
    game.run(1, super::still);
    let (pushed, _) = game.clients[0].0.steered_inputs();
    // How far below the server's box (as drawn) the correction draws it, and since when it has
    // been under a centimetre.
    let below = |game: &Game| -game.clients[0].0.steered_by().0.dot(up);
    let (mut inside, mut deepest, mut round_trip, mut avatar) = (1, below(&game), None, 0.0_f64);
    for tick in 2..=120 {
        game.run(1, super::still);
        deepest = deepest.max(below(&game));
        if below(&game) > 0.01 {
            inside = tick;
        }
        // The push applied by the server at the moment drawn: the round trip as she sees it.
        let c = &game.clients[0].0;
        if round_trip.is_none() && c.steered_inputs().1 >= f64::from(pushed) {
            round_trip = Some(tick);
        }
        // (Her avatar as predicted, apart: the server's hands push her up as they press it down,
        // which her prediction does not know.)
        let w = &game.server.world;
        let real = w.world.bodies[w.index(ada).expect("there")]
            .structure
            .position[0];
        avatar = avatar.max((c.poses()[&ada].position - real).dot(up).abs());
    }
    let round_trip = f64::from(round_trip.expect("the push came round")) * TICK;
    let server = (box_at(&game) - game.server.world.ground_under(box_at(&game))).dot(up) - 0.2;
    let inside = f64::from(inside) * TICK;
    println!(
        "pushed 150 mm into the ground: drawn {:.1} mm in it at most, over 1 cm for {:.0} ms (the \
         round trip {:.0} ms); the server's box {:.1} mm above it; her avatar drawn {:.0} mm \
         off the server's",
        deepest * 1e3,
        inside * 1e3,
        round_trip * 1e3,
        server * 1e3,
        avatar * 1e3
    );
    // Since W3-13 the client steps the server's own steered law against its prediction
    // world's touches — the terrain is in that world, as on the server — so the box is
    // drawn stopped at the surface the frame the push is aimed, and stays there: never
    // drawn inside the ground, however long the push is held, and no snap-back when the
    // server's word arrives (the correction stays under a centimetre throughout). This
    // replaces the old expectation (drawn where steered, up to 142 mm in for a round
    // trip, then held at the surface by the display tether): the same physical fact —
    // the load rests on the ground, drawn there — now holds from the first frame.
    assert!(
        deepest < 0.01,
        "drawn stopped at the surface: {deepest} m in"
    );
    assert!(inside <= 2.0 * TICK, "in the ground {inside} s");
    assert!(
        below(&game) < 0.01,
        "resting at the surface: {} m",
        below(&game)
    );
    assert!(
        server > -0.02,
        "the server's box {server} m into the ground"
    );
}

#[test]
fn a_load_pushed_against_a_post_is_drawn_stopped_the_frame_it_is_aimed_there() {
    // The user's complaint behind W3-13, as a test: a carried box aimed into a standing
    // post must be drawn stopped against it the same frame — not drawn through it for a
    // round trip and then snapped back to where the server stopped it.
    let (mut game, _ada, id, hold, _up, east) = holding();
    let box_pos = |game: &Game| {
        let w = &game.server.world;
        w.world.bodies[w.index(id).expect("there")]
            .structure
            .position[0]
    };
    let extent = |half: DVec3| {
        creeer_physics::world::shape::Shape::Box { half }.extent(DQuat::IDENTITY, east)
    };
    let by = box_pos(&game);
    // A fixed post 5 cm east of the box's face, centred on the box: a static shape in
    // the server's world, and the same shape among the client's prediction statics
    // (as the real client sets the trunks it meets). Fixed geometry the box cannot
    // shove aside and the prediction cannot lose between snapshots.
    let post_half = DVec3::new(0.25, 1.0, 0.25);
    let post_at = by + east * (extent(DVec3::splat(0.2)) + extent(post_half) + 0.05);
    let post_shape = creeer_physics::world::shape::StaticShape::Box {
        center: post_at,
        rotation: DQuat::IDENTITY,
        half: post_half,
    };
    game.server.world.world.statics.push(post_shape.clone());
    game.clients[0].0.set_statics(vec![post_shape]);
    // How far past touching the post the drawn box is (m along east; the aim below asks
    // for 6 cm past it).
    let contact_east = (post_at - east * extent(post_half)).dot(east) - extent(DVec3::splat(0.2));
    let into_post = |game: &Game, id: EntityId| {
        let pose = game.clients[0].0.poses()[&id];
        let box_extent = creeer_physics::world::shape::Shape::Box {
            half: DVec3::splat(0.2),
        }
        .extent(pose.orientation, east);
        pose.position.dot(east) - (contact_east + extent(DVec3::splat(0.2)) - box_extent)
    };
    let settled = into_post(&game, id);
    assert!(settled < 0.01, "settled clear of the post: {settled}");
    // Aim 6 cm past the face as a fixed avatar-relative offset, held still: before the
    // brace (character::Intent::brace) the push reaction crept ada backwards under the
    // sustained grip pull and carried this aim — and the box — 62 mm short of the face
    // however long it was held. Bracing holds her place, so the box rests at the face.
    game.clients[0].0.set_hold(Some(Hold {
        offset: hold.offset + east * (-settled + 0.06),
        ..hold
    }));
    game.run(1, super::still);
    let first = into_post(&game, id);
    let (mut deepest, mut jump) = (first, 0.0_f64);
    let mut last = game.clients[0].0.poses()[&id].position;
    for _ in 0..120 {
        game.run(1, super::still);
        deepest = deepest.max(into_post(&game, id));
        let now = game.clients[0].0.poses()[&id].position;
        jump = jump.max((now - last).length());
        last = now;
    }
    let pen = into_post(&game, id);
    let (by_len, by_turn) = game.clients[0].0.steered_by();
    println!(
        "aimed 60 mm past touching the post: drawn {:.1} mm into it in the first frame, {:.1} mm at \
         most; a frame moved {:.1} mm at most; at rest {:.1} mm into it, correction \
         {:.2} mm, {:.4} rad",
        first * 1e3,
        deepest * 1e3,
        jump * 1e3,
        pen * 1e3,
        by_len * 1e3,
        by_turn
    );
    // Stopped the same frame, never drawn materially into the post afterwards, and no
    // snap-back when the server's word arrives: the drawn pose moves by at most a law
    // step a frame on the way (its lead over the server during transit is the prediction
    // doing its job; a snap would be a jump, measured here), and comes to the server's
    // exactly at rest.
    assert!(
        first < 0.01,
        "drawn into the post in the first frame: {first} m"
    );
    assert!(deepest < 0.02, "drawn into the post at most {deepest} m");
    assert!(jump < 0.045, "a snap of {jump} m in one frame");
    // At rest the box lies against the face, not merely clear of it: the server's own
    // touch gap at the post (the narrow phase's measure, corner geometry included —
    // the east-axis extent measure above reads ~10 mm past at this yaw) is within
    // 5 mm of touching, and the drawn pose has come to the server's.
    let rest_gap = {
        let w = &game.server.world.world;
        let idx = game.server.world.index(id).expect("there");
        w.touching(idx, 0.01)
            .iter()
            .filter(|t| t.other.is_none() && t.normal.dot(east) < -0.5)
            .map(|t| t.gap)
            .fold(f64::INFINITY, f64::min)
    };
    assert!(
        rest_gap.abs() < 0.005 && by_len.length() < 0.005 && by_turn < 1e-3,
        "rest gap {rest_gap} m, correction {by_len} {by_turn}, east pen {pen}"
    );
}
