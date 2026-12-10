//! End-to-end integration test for G3.1 mechanical power inside [`ServerWorld`] & [`Play`]:
//! mounts a winch + hand crank above a real 25 kg granite block, hooks the rope, cranks it,
//! verifies the granite block is physically hoisted by the physics solver, and checks client
//! replication of `MechNetState`.

use crate::play::Play;
use crate::play::record::Act;
use crate::play::scenes::{terrain, world};
use creeer_net::message::{Command, MechCommand, MechSpec};

#[test]
fn cranked_winch_physically_hoists_granite_block_and_replicates() {
    let terrain = terrain();
    let mut w = world(terrain.clone());
    w.creative = true;
    let site = w.prepare_bridge_site();
    let block = site.item("granite block", 0).expect("granite block laid");
    let up = site.stand.normalize();
    let mut play = Play::new(w, "mech_winch", &["ada"], &terrain);
    // Let the granite block settle on the bank.
    for _ in 0..30 {
        play.tick(&[Act::default()]);
    }
    let start_pos = {
        let i = play.server.world.index(block).unwrap();
        play.server.world.world.bodies[i].structure.position[0]
    };
    let drum_at = start_pos + up * 2.2;
    let axis = site.along;
    // Mount axle anchored in world above the block, attach winch & crank, hook the block.
    let mut setup = Act::default();
    setup.commands.push(Command::Mech(MechCommand::MountAxle {
        host: None,
        at: drum_at,
        axis,
        radius: 0.05,
        length: 0.9,
    }));
    setup.commands.push(Command::Mech(MechCommand::Attach {
        axle: 1,
        spec: MechSpec::Winch {
            radius: 0.12,
            max_rope: 8.0,
        },
        along: 0.0,
    }));
    setup.commands.push(Command::Mech(MechCommand::Attach {
        axle: 1,
        spec: MechSpec::Crank { arm_radius: 0.35 },
        along: 0.35,
    }));
    setup.commands.push(Command::Mech(MechCommand::HookWinch {
        winch: 2,
        target: Some(block),
    }));
    setup
        .commands
        .push(Command::Mech(MechCommand::Crank { crank: 3, dir: 1 }));
    play.tick(&[setup]);
    for _ in 0..150 {
        play.tick(&[Act::default()]);
    }
    let end_pos = {
        let i = play.server.world.index(block).unwrap();
        play.server.world.world.bodies[i].structure.position[0]
    };
    let rise = (end_pos - start_pos).dot(up);
    assert!(
        rise > 0.35,
        "cranked winch should hoist 25 kg granite block in real physics: rose {rise:.2} m"
    );
    // Client must have received replicated mechanical state.
    let mech = &play.client(0).mech;
    assert_eq!(mech.parts.len(), 3, "axle + winch + crank replicated");
    assert!(
        mech.parts[0].speed > 0.5,
        "client sees live spinning shaft speed"
    );
}

#[test]
fn mech_showcase_spins_wind_stations_hoists_on_left_click_and_runs_saw() {
    let terrain = terrain();
    let mut w = world(terrain);
    let (stand, _, _) = w.prepare_mech_showcase();
    let up = stand.normalize();
    for _ in 0..180 {
        w.step();
    }
    let view = w.mech_view();
    assert!(view.parts.len() >= 26, "all 4 stations populated");
    assert_eq!(
        view.belts.len(),
        3,
        "hammer belt + sawbench belt + slip-rig belt"
    );
    // Station 1 windmill rotor (id 1) and belted trip-hammer shaft (id 4) both spinning in breeze.
    let s1_top = view.parts.iter().find(|p| p.id == 1).unwrap().speed.abs();
    let s1_bot = view.parts.iter().find(|p| p.id == 4).unwrap().speed.abs();
    assert!(
        s1_top > 1.0 && s1_bot > s1_top * 1.2,
        "belt 1.5x speed-up: {s1_top} -> {s1_bot}"
    );
    // Station 3 wind rotor (id 13) stepped up 3:1 to intermediate (id 16) and belted to saw (id 19).
    let s3_top = view.parts.iter().find(|p| p.id == 13).unwrap().speed.abs();
    let s3_saw = view.parts.iter().find(|p| p.id == 19).unwrap().speed.abs();
    assert!(
        s3_top > 1.0 && s3_saw > s3_top * 2.3,
        "3:1 saw gear + belt step-up: {s3_top} -> {s3_saw}"
    );
    // Station 2: holding plain Left Click (dir = +1) on crank (id 8) hoists the hooked granite block UP!
    let winch = view.parts.iter().find(|p| p.id == 12).unwrap();
    let block_id = winch.hooked.expect("station 2 granite block hooked");
    let start_h = w.world.bodies[w.index(block_id).unwrap()]
        .structure
        .position[0]
        .dot(up);
    // A real player standing at the crank (hands within reach of it).
    let crank_pos = view.parts.iter().find(|p| p.id == 8).unwrap().pos;
    let feet = crank_pos - up * 1.4;
    let turner = w.add_body(
        creeer_sim::character::body(feet, feet.normalize(), 1.0 / 60.0),
        Some("ada".into()),
    );
    w.apply_mech(&MechCommand::Crank { crank: 8, dir: 1 }, Some(turner))
        .expect("crank command applied");
    let idle = creeer_net::message::AvatarInput::default();
    for _ in 0..160 {
        w.steer(turner, &idle);
        w.step();
    }
    let end_h = w.world.bodies[w.index(block_id).unwrap()]
        .structure
        .position[0]
        .dot(up);
    assert!(
        end_h - start_h > 0.25,
        "plain Left Click on Station 2 crank must hoist granite block UP: Δh = {:.2} m",
        end_h - start_h
    );
}

#[test]
fn standing_player_does_not_drift_or_lean_in_wind() {
    let terrain = terrain();
    let mut w = world(terrain.clone());
    w.prepare_mech_showcase();
    let mut play = Play::new(w, "mech_stand", &["ada"], &terrain);
    for _ in 0..40 {
        play.tick(&[Act::default()]);
    }
    let id = play.server.world.avatars()[0];
    let p0 = play.server.world.world.bodies[play.server.world.index(id).unwrap()]
        .structure
        .position[0];
    for _ in 0..180 {
        play.tick(&[Act::default()]);
    }
    let b = &play.server.world.world.bodies[play.server.world.index(id).unwrap()];
    let p1 = b.structure.position[0];
    let up = p1.normalize();
    let drift = (p1 - p0).length();
    let tilt_cos = (b.structure.orientation[0] * creeer_math::glam::DVec3::Y).dot(up);
    assert!(
        drift < 0.03,
        "standing player must not drift in 7 m/s wind: drifted {drift:.3} m"
    );
    assert!(
        tilt_cos > 0.998,
        "standing player must stay upright in wind: cos(tilt)={tilt_cos:.4}"
    );
}

#[test]
fn walking_around_mech_showcase_stations_never_explodes_prediction() {
    let terrain = terrain();
    let mut w = world(terrain.clone());
    let (_, east, north) = w.prepare_mech_showcase();
    let mut play = Play::new(w, "mech_walk", &["ada"], &terrain);
    // Walk right up to the clamped gantry stations and sweep along all four stations.
    for tick in 0..240 {
        let dir = if tick < 90 { east * 2.5 } else { north * 2.5 };
        play.tick(&[Act {
            walk: dir,
            ..Act::default()
        }]);
    }
    let id = play.server.world.avatars()[0];
    let pos = play.server.world.world.bodies[play.server.world.index(id).unwrap()]
        .structure
        .position[0];
    let ground = play.server.world.ground_under(pos);
    let alt = (pos - ground).dot(ground.normalize());
    assert!(
        alt > 0.5 && alt < 2.5,
        "player must stay grounded near showcase gantries (never launched to atmosphere): alt={alt:.2} m"
    );
}

/// A crank engagement lives only while its player stands at the crank: a nonexistent or
/// non-crank part, a fake player, or a player who is gone must leave the shaft to its
/// bearing friction alone (mech #7).
#[test]
fn crank_engagement_ends_with_the_player() {
    use super::tests::world;
    use creeer_net::entity::EntityId;

    let mut w = world();
    let ada = w.avatar_of("ada");
    let spawn = w.spawn();
    let up = spawn.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let at = spawn + east * 0.8 + up * 1.0;
    w.apply_mech(
        &MechCommand::MountAxle {
            host: None,
            at,
            axis: east,
            radius: 0.04,
            length: 0.8,
        },
        None,
    )
    .unwrap();
    w.apply_mech(
        &MechCommand::Attach {
            axle: 1,
            spec: MechSpec::Crank { arm_radius: 0.30 },
            along: 0.0,
        },
        None,
    )
    .unwrap();
    // Refused: no such part, not a crank, no such player.
    assert!(
        w.apply_mech(&MechCommand::Crank { crank: 99, dir: 1 }, Some(ada))
            .is_err()
    );
    assert!(
        w.apply_mech(&MechCommand::Crank { crank: 1, dir: 1 }, Some(ada))
            .is_err()
    );
    assert!(
        w.apply_mech(
            &MechCommand::Crank { crank: 2, dir: 1 },
            Some(EntityId(999))
        )
        .is_err()
    );
    w.apply_mech(&MechCommand::Crank { crank: 2, dir: 1 }, Some(ada))
        .unwrap();
    let idle = creeer_net::message::AvatarInput::default();
    for _ in 0..60 {
        w.steer(ada, &idle);
        w.step();
    }
    let spun = w.mech_view().parts[0].speed.abs();
    assert!(spun > 2.0, "cranked shaft should spin up: {spun}");
    // The player entity goes away (disconnect/removal): no phantom hands remain.
    let map = w.world.retain_bodies(|i, _| w.ids[i] != ada);
    w.surroundings.retain(&map);
    (w.ids, w.players) = (
        map.iter()
            .zip(&w.ids)
            .filter_map(|(m, id)| m.map(|_| *id))
            .collect(),
        map.iter()
            .zip(&w.players)
            .filter_map(|(m, p)| m.map(|_| p.clone()))
            .collect(),
    );
    w.reindex();
    let mut speeds = Vec::new();
    for _ in 0..12 {
        for _ in 0..5 {
            w.step();
        }
        speeds.push(w.mech_view().parts[0].speed.abs());
    }
    assert!(
        w.mech.cranks.is_empty(),
        "crank map emptied with the player"
    );
    for pair in speeds.windows(2) {
        if pair[0] > 0.2 {
            assert!(
                pair[1] < pair[0],
                "shaft decays under bearing friction alone: {speeds:?}"
            );
        }
    }
    assert!(
        *speeds.last().unwrap() < spun * 0.5,
        "no constant-speed plateau from phantom cranking: {speeds:?} (was {spun})"
    );
}

/// A machine bolted to a resting frame must not vanish because the frame parks unseen
/// 3 km away: parked is absent for a while, not destroyed (mech #1).
#[test]
fn mech_parts_survive_host_parking() {
    use super::tests::{above, world};
    use creeer_math::glam::DVec3;

    let mut w = world();
    let ada = w.avatar_of("ada");
    let centre = w.world.bodies[w.index(ada).unwrap()].structure.position[0];
    // A crate 4 km east, left to rest there.
    w.apply(&Command::Crate(above(&w, 4_000.0, 0.6)), None)
        .unwrap();
    let frame = *w.ids().last().unwrap();
    for _ in 0..180 {
        for id in w.avatars() {
            w.steer(id, &creeer_net::message::AvatarInput::default());
        }
        w.step();
    }
    let frame_pos = w.world.bodies[w.index(frame).unwrap()].structure.position[0];
    let up = frame_pos.normalize();
    let (east, _) = creeer_terrain::geology::deposits::tangent_frame(up);
    let mount = |w: &mut super::ServerWorld, at: DVec3| {
        w.apply_mech(
            &MechCommand::MountAxle {
                host: Some(frame),
                at,
                axis: east,
                radius: 0.05,
                length: 0.9,
            },
            None,
        )
        .expect("axle mounted on the frame");
    };
    mount(&mut w, frame_pos + up * 0.8);
    mount(&mut w, frame_pos + east * 1.2 + up * 0.8);
    for (axle, along) in [(1_u32, 0.0_f64), (2, 0.0)] {
        w.apply_mech(
            &MechCommand::Attach {
                axle,
                spec: MechSpec::Pulley { radius: 0.2 },
                along,
            },
            None,
        )
        .expect("pulley attached");
    }
    w.apply_mech(
        &MechCommand::LinkBelt {
            a: 3,
            b: 4,
            pretension: 300.0,
        },
        None,
    )
    .expect("belt linked");
    let view = w.mech_view();
    assert_eq!(view.parts.len(), 4, "two axles and two pulleys mounted");
    assert_eq!(view.belts.len(), 1);
    let revision = w.mech_revision();
    let run = |w: &mut super::ServerWorld, centres: &[DVec3]| {
        for id in w.avatars() {
            w.steer(id, &creeer_net::message::AvatarInput::default());
        }
        w.regions(centres);
        w.step();
    };
    let mut ticks = 0;
    while !w.is_parked(frame) {
        run(&mut w, &[centre]);
        ticks += 1;
        assert!(ticks < 3_000, "the frame never parked");
    }
    assert!(w.index(frame).is_none(), "parked frame leaves the live ids");
    for _ in 0..10 {
        run(&mut w, &[centre]);
    }
    let view = w.mech_view();
    assert_eq!(
        view.parts.len(),
        4,
        "parked host keeps its machine: {view:?}"
    );
    assert_eq!(view.belts.len(), 1);
    assert_eq!(
        w.mech_revision(),
        revision,
        "parking must not delete (or revise) the machine"
    );
    // Coming back near puts the frame (and its machine) back.
    let mut ticks = 0;
    while w.index(frame).is_none() {
        run(&mut w, &[frame_pos]);
        ticks += 1;
        assert!(ticks < 3_000, "the frame never came back");
    }
    for _ in 0..10 {
        run(&mut w, &[frame_pos]);
    }
    let view = w.mech_view();
    assert_eq!(
        view.parts.len(),
        4,
        "machine still there after the frame returned"
    );
    assert_eq!(view.belts.len(), 1);
}
