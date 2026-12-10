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
    w.apply_mech(
        &MechCommand::Crank { crank: 8, dir: 1 },
        Some(creeer_net::entity::EntityId(999)),
    )
    .expect("crank command applied");
    for _ in 0..160 {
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

/// Standing in the showcase's 7 m/s wind: she does not lean, and she creeps downwind at the
/// gait damper's terminal speed — no more. The drag is ½·1.225·7²·A with A the torso box's
/// mean projected area (its surface/4 ≈ 0.62 m²): ≈18 N. Standing still is a velocity damper
/// (105 kg over the 0.25 s gait response ≈ 420 N·s/m), so the creep settles at F/c ≈ 4.4 cm/s
/// (measured drift 0.114 m in 3 s). Planted feet would grip instead (μN ≈ 900 N) — the sole
/// has no anchor yet (`docs/future-improvements.md`, "A sole's grip has no anchor"; ADR-0042
/// measured the in-step soles damper and rejected it for what it moved). Until then the
/// honest gate is the creep bound itself: under 0.15 m in 3 s, still creeping (not sliding or
/// accelerating) in the last second, and upright throughout (the wind's ~18 N·m against the
/// balance's 5,000 N·m/rad is milliradians). The 0.03 m gate this replaces was only ever met
/// by sparing avatars from the air altogether (fda99fd, removed: ADR-0023 amended).
#[test]
fn standing_player_in_wind_creeps_at_its_dampers_speed_and_does_not_lean() {
    let terrain = terrain();
    let mut w = world(terrain.clone());
    w.prepare_mech_showcase();
    let mut play = Play::new(w, "mech_stand", &["ada"], &terrain);
    for _ in 0..40 {
        play.tick(&[Act::default()]);
    }
    let id = play.server.world.avatars()[0];
    let at = |play: &Play| {
        play.server.world.world.bodies[play.server.world.index(id).unwrap()]
            .structure
            .position[0]
    };
    let p0 = at(&play);
    for _ in 0..120 {
        play.tick(&[Act::default()]);
    }
    let p_mid = at(&play);
    for _ in 0..60 {
        play.tick(&[Act::default()]);
    }
    let b = &play.server.world.world.bodies[play.server.world.index(id).unwrap()];
    let p1 = b.structure.position[0];
    let up = p1.normalize();
    let drift = (p1 - p0).length();
    let last_second = (p1 - p_mid).length();
    let tilt_cos = (b.structure.orientation[0] * creeer_math::glam::DVec3::Y).dot(up);
    assert!(
        drift < 0.15,
        "standing player creeping faster than F/c in 7 m/s wind: drifted {drift:.3} m in 3 s"
    );
    assert!(
        last_second < 0.06,
        "still accelerating in its last second: {last_second:.3} m"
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
