//! A carved piece at rest on a bench costs about what its support costs, not its hull count
//! (ADR-0119 phase 2b, acceptance (c)): the flush faces of one body on one fixed surface
//! press as one patch (`creeer_physics::world::detect_reduce`).
//!
//! Wall-clock tests: `tick_budget` in the names puts them on the serial lane. Each reports
//! the least median over a few windows (a window preempted by other work does not decide).

use super::tests_concave_step::{blank_with, scene};
use super::tests_sever_hulls::pocket;
use super::*;
use std::time::Instant;

/// The least median step (ms) over `windows` windows of 30 ticks of the blank with `bores`
/// bores (a pocket cut in it) resting on the bench, and how many hulls it has.
fn median_step_ms(bores: usize, windows: usize) -> (f64, usize) {
    let mut blank = blank_with(bores);
    pocket(&mut blank, 0.15, -0.15, 0.06);
    let parts = blank.components_with_law(None);
    let make = |p: &SolidBody, about: DVec3| p.physics_hulls(about);
    let hulls: usize = parts.iter().map(|p| make(p, DVec3::ZERO).len()).sum();
    let mut best = f64::INFINITY;
    for _ in 0..windows {
        let (mut world, ids) = scene(&parts, &make);
        let mut ms = Vec::new();
        for _ in 0..30 {
            let t = Instant::now();
            world.step();
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        for &i in &ids {
            assert!(
                world.bodies[i].structure.angular_velocity[0].length() < 0.05,
                "a piece at rest on the bench spins"
            );
        }
        ms.sort_by(f64::total_cmp);
        best = best.min(ms[ms.len() / 2]);
    }
    (best, hulls)
}

#[test]
fn tick_budget_resting_blank_with_forty_hulls_steps_in_half_a_millisecond() {
    let (median, hulls) = median_step_ms(5, 7);
    eprintln!("resting blank, {hulls} hulls: median step {median:.3} ms (before: 0.59)");
    assert!(hulls >= 40, "the scene is a many-hull body: {hulls}");
    assert!(median <= 0.5, "median step {median:.3} ms over 0.5 ms");
}

#[test]
fn tick_budget_resting_stress_blank_with_two_hundred_hulls_steps_in_a_millisecond() {
    let (median, hulls) = median_step_ms(49, 5);
    eprintln!("resting stress blank, {hulls} hulls: median step {median:.3} ms (before: 3.5)");
    assert!(hulls >= 160, "the scene is the stress blank: {hulls}");
    assert!(median <= 1.0, "median step {median:.3} ms over 1.0 ms");
}

#[test]
fn a_many_hull_blank_at_rest_on_a_bench_falls_asleep_and_then_costs_nothing() {
    let mut blank = blank_with(5);
    pocket(&mut blank, 0.15, -0.15, 0.06);
    let parts = blank.components_with_law(None);
    let (mut world, ids) = scene(&parts, &|p, about| p.physics_hulls(about));
    for _ in 0..1200 {
        world.step();
    }
    assert!(
        ids.iter().all(|&i| world.bodies[i].sleep.asleep),
        "the pieces sleep"
    );
    let t = Instant::now();
    for _ in 0..100 {
        world.step();
    }
    let per_tick = t.elapsed().as_secs_f64() * 1e3 / 100.0;
    assert!(
        per_tick < 0.1,
        "a sleeping body costs {per_tick:.3} ms a tick"
    );
}
