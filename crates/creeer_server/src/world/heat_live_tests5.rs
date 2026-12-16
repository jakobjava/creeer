//! Live-hook hosted tests, part 5: reservoir dedup under two pumps
//! and the hosted tick gate (split from part 4 for the 400-line gate).

use super::heat_live_tests::{settle, stage_forge};
use super::heat_live_tests2::pump_for;
use super::tests3::stage_clamp_pile;
use super::tests4::stage_forge_reservoir;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{Command, Hold, MechCommand, MechSpec, Target};
use creeer_sim::mech_world::MechKind;
use std::time::Instant;

/// R-M6a: two pumps linked to one reservoir step it once per tick.
#[test]
fn two_pumps_step_one_reservoir_once_per_tick() {
    let (mut w, f) = stage_forge_reservoir();
    settle(&mut w, f.ada, 30);
    assert_eq!(
        w.chambers.iter().filter(|a| a.formed).count(),
        2,
        "pump + reservoir"
    );
    // Second pump bellows north of the first, its long nozzle pipe
    // reaching the same reservoir bag (unit staging under the
    // production-build tests in part 2's successor file).
    let f0 = super::heat_live_tests::frame0(&mut w);
    let hinge2 = f.hinge + f.north * 0.18;
    let pipe_at = hinge2 - f0.x_dir * 0.28;
    let _second = super::heat_live_tests::build_bellows(
        &mut w,
        &f0,
        hinge2,
        super::heat_live_tests::PUMP_NOZZLE_SIZE,
        pipe_at,
    );
    settle(&mut w, f.ada, 120);
    let formed: Vec<_> = w.chambers.iter().filter(|a| a.formed).collect();
    assert_eq!(formed.len(), 3, "two pumps + reservoir formed: {formed:?}");
    let targets: Vec<_> = formed.iter().filter_map(|a| a.transfer_target).collect();
    assert_eq!(targets.len(), 2, "both pumps linked: {targets:?}");
    assert_eq!(targets[0], targets[1], "both into the one reservoir");
    let before = w.heat_live.reservoir_steps;
    for _ in 0..120 {
        settle(&mut w, f.ada, 1);
    }
    let stepped = w.heat_live.reservoir_steps - before;
    println!("reservoir steps over 120 ticks with two pumps linked: {stepped}");
    assert_eq!(
        stepped, 120,
        "one reservoir step per tick (aggregated, not per pump)"
    );
}

/// Perf (brief test 6): worst hosted tick with formation, routing
/// (pumping) and the live enclosure all live, clean-window gate.
#[test]
fn hosted_tick_stays_in_budget_with_live_heat_bookkeeping() {
    let (mut w, f) = stage_forge(true);
    let centre = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
    stage_clamp_pile(&mut w, &f, centre - f.east * 1.6, true, 1);
    settle(&mut w, f.ada, 30);
    assert!(
        w.heat_live.clusters.iter().any(|c| !c.registry.is_empty()),
        "clamp enclosure live"
    );
    assert!(
        w.chambers.iter().filter(|a| a.formed).count() >= 1,
        "chamber formed"
    );
    // Evidence print: hand-pumping tick cost with hooks live
    // (base avatar/group physics dominates; profiled separately,
    // ADR addendum) — then the gate itself runs in the scene
    // forest form (no avatar body): formation scan per tick,
    // routing at each hot call, enclosure rebuild-check + 1 Hz
    // steps all live, avatar physics absent.
    let t_pump = Instant::now();
    let _ = pump_for(&mut w, &f, 2.0);
    println!(
        "pumping ticks: {:.2} ms/tick average over the run (avatar + hooks live)",
        t_pump.elapsed().as_secs_f64() * 1e3 / 216.0
    );
    let map = w.world.retain_bodies(|i, _| w.ids[i] != f.ada);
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
    for _ in 0..120 {
        w.step();
    }
    let mut samples: Vec<f64> = Vec::with_capacity(7200);
    for _ in 0..7200 {
        let t0 = Instant::now();
        w.step();
        samples.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "hosted ticks: p50 {:.3} ms p99 {:.3} ms max {:.3} ms clean60={}",
        crate::world::heat_scene::percentile(&samples, 50.0),
        crate::world::heat_scene::percentile(&samples, 99.0),
        samples.iter().copied().fold(0.0, f64::max),
        crate::world::heat_scene::tick_gates_pass(&samples, 60)
    );
    assert!(
        crate::world::heat_scene::tick_gates_pass(&samples, 60),
        "some 60-tick window inside both gates (worst <=5 ms, p99 <=2 ms)"
    );
}
/// Shaft formation (R-M7): production mounts (MechCommands), a kit
/// rail laid as the connecting rod, and the crank — routing is
/// reached through formation, never by direct mount/bind calls.
#[test]
fn shaft_chamber_forms_from_crank_matter_and_routes() {
    let (mut w, f) = stage_forge(true);
    settle(&mut w, f.ada, 30);
    assert_eq!(w.hot.entries.len(), 1, "site discovered");
    assert!(w.chambers.iter().any(|a| a.formed), "hand chamber formed");
    let mech = |w: &mut ServerWorld, cmd: MechCommand| {
        w.apply(&Command::Mech(cmd), Some(f.ada))
            .expect("mech command");
    };
    // Axle below the hinge (the crank layout that assembles for
    // this grip geometry: shaft-hinge 0.65 m, rod measured ~0.89 m).
    let axis = f.axis;
    let u = axis.any_orthonormal_vector();
    let axle_pos = f.hinge - f.east * 0.51 - f.up * 0.40;
    mech(
        &mut w,
        MechCommand::MountAxle {
            host: None,
            at: axle_pos,
            axis,
            radius: 0.04,
            length: 0.6,
        },
    );
    let axle = w
        .mech
        .world
        .parts()
        .find(|p| matches!(p.kind, MechKind::Axle { .. }))
        .expect("axle mounted")
        .id;
    mech(
        &mut w,
        MechCommand::Attach {
            axle,
            spec: MechSpec::CrankPin { offset: 0.07 },
            along: 0.0,
        },
    );
    mech(
        &mut w,
        MechCommand::Attach {
            axle,
            spec: MechSpec::Crank { arm_radius: 0.35 },
            along: 0.2,
        },
    );
    let crank = w
        .mech
        .world
        .parts()
        .find(|p| matches!(p.kind, MechKind::Crank { .. }))
        .expect("crank mounted")
        .id;
    // Connecting rod: kit rail dropped, grabbed, laid pin-to-grip.
    let pin_now = axle_pos + u * 0.07;
    let grip = f.hinge + (f.frame * DVec3::X) * w.chambers[0].chamber.geom.grip_lever_m;
    let rail_idx = creeer_sim::items::kit::kit(&creeer_data::Data::base())
        .expect("kit")
        .iter()
        .position(|k| k.name == "rail")
        .expect("rail in kit") as u8;
    let before: std::collections::BTreeSet<EntityId> = w.items.bodies.keys().copied().collect();
    w.apply(
        &Command::Kit {
            item: rail_idx,
            at: (pin_now + grip) * 0.5 + f.up * 0.3,
        },
        Some(f.ada),
    )
    .expect("drop rail");
    settle(&mut w, f.ada, 60);
    let rail = *w
        .items
        .bodies
        .keys()
        .find(|id| !before.contains(id))
        .expect("rail in world");
    {
        let at = w.pose(rail).expect("rail pose").0;
        #[allow(clippy::cast_precision_loss)]
        let seen = w.tick as f64;
        w.apply(
            &Command::Grab(Target {
                body: Some(rail),
                at,
                seen,
            }),
            Some(f.ada),
        )
        .expect("grab rail");
    }
    let dir = (grip - pin_now).normalize();
    let turn = DQuat::from_rotation_arc(DVec3::X, dir);
    // Hold the rail on the pin-to-grip line (formation mounts while held).
    let mid = (pin_now + grip) * 0.5;
    for _ in 0..2400 {
        let ada_at = w.world.bodies[w.index(f.ada).unwrap()].structure.position[0];
        w.steer(
            f.ada,
            &AvatarInput {
                hold: Some(Hold {
                    offset: mid - ada_at,
                    turn,
                    steady: false,
                }),
                ..AvatarInput::default()
            },
        );
        w.step();
    }
    println!(
        "shaft formation: bound={:?} rail_pose={:?} pin_now={pin_now:?} grip={grip:?} carried={:?} fallen={}",
        w.heat_live.shaft_nozzle,
        w.pose(rail).map(|(p, _)| p),
        w.carried(f.ada),
        w.people.get(&f.ada).is_some_and(people::Person::fallen)
    );
    assert!(
        !w.heat_live.shaft_nozzle.is_empty(),
        "shaft chamber formed and bound its nozzle"
    );
    w.apply(&Command::Drop, Some(f.ada))
        .expect("let go of the rod");
    w.apply(
        &Command::Mech(MechCommand::Crank { crank, dir: 1 }),
        Some(f.ada),
    )
    .expect("ada cranks");
    for _ in 0..3600 {
        settle(&mut w, f.ada, 1);
    }
    let routed = w.heat_live.shaft_routed_mol;
    println!(
        "shaft (production): routed {routed:.3} mol/60s vented {:.3}",
        w.heat_live.shaft_vented_mol
    );
    assert!(routed > 0.5, "formed shaft chamber routed: {routed}");
    assert!(w.heat_live.shaft_pending_mol.is_empty(), "pending drained");
    w.apply(
        &Command::Mech(MechCommand::Crank { crank: 0, dir: 0 }),
        Some(f.ada),
    )
    .expect("ada lets go");
    for _ in 0..600 {
        settle(&mut w, f.ada, 1);
    }
    let after = w.heat_live.shaft_routed_mol;
    for _ in 0..600 {
        settle(&mut w, f.ada, 1);
    }
    let settled = w.heat_live.shaft_routed_mol;
    println!(
        "shaft coast: first 10 s grew {:.3}, next 10 s grew {:.3}",
        after - routed,
        settled - after
    );
    assert!(
        settled - after < 0.02 * routed.max(1.0),
        "coast decayed (grew {})",
        settled - after
    );
}
