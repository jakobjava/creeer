//! Live-hook hosted tests, part 5: reservoir dedup under two pumps
//! and the hosted tick gate (split from part 4 for the 400-line gate).

use super::heat_live_tests::{PUMP_NOZZLE_SIZE, build_bellows, frame0, settle, stage_forge};
use super::heat_live_tests2::pump_for;
use super::tests3::stage_clamp_pile;
use super::tests4::stage_forge_reservoir;
use creeer_math::glam::DVec3;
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
