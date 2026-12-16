//! Profiling harness (ignored): a slab step while a fresh chip spins on it, the hosted
//! post-severance tick; per-phase profile with `--features profile`, ADR-0117.

use super::step_perf_tests::{spawn_fragments, stage};
use super::*;
use creeer_math::glam::DVec3;
use std::time::Instant;

/// The scene of `step_perf_tests` with the first top fragment kicked to spin `spin` rad/s.
pub(super) fn spinning_scene(spin: f64) -> World {
    let mut world = stage();
    spawn_fragments(&mut world);
    let s = &mut world.bodies[1].structure;
    s.angular_velocity[0] = DVec3::new(0.3, 0.2, 1.0).normalize() * spin;
    world
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
#[ignore = "profiling harness"]
fn profile_spin() {
    for spin in [0.0, 3.0, 6.0, 9.0, 14.0, 22.0] {
        let mut worst = 0.0f64;
        let mut line = String::new();
        let mut world = spinning_scene(spin);
        for tick in 0..12 {
            let _ = crate::profile::take();
            let t = Instant::now();
            world.step();
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let s = crate::profile::take();
            let f = |k: crate::profile::Slot| s[k as usize] as f64 / 1e6;
            worst = worst.max(ms);
            use crate::profile::Slot as S;
            line += &format!(
                "\n  t{tick}: {ms:.2} ms steps={} redo={} detect={:.2} pass={:.2} (setup {:.2} gw {:.2}) after={:.2}",
                s[S::WorldSteps as usize],
                s[S::TurnRedos as usize],
                f(S::Detect),
                f(S::Pass),
                f(S::PassSetup),
                f(S::GroupWorld),
                f(S::After)
            );
        }
        eprintln!("spin {spin}: worst {worst:.2} ms{line}");
    }
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
#[ignore = "profiling harness"]
fn profile_spin_min() {
    use crate::profile::Slot as S;
    for spin in [0.0, 9.0, 22.0] {
        let mut best: Option<(f64, f64, f64, f64, u64)> = None;
        for _ in 0..40 {
            let mut world = spinning_scene(spin);
            let _ = crate::profile::take();
            let t = Instant::now();
            world.step();
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let s = crate::profile::take();
            let f = |k: S| s[k as usize] as f64 / 1e6;
            let row = (
                ms,
                f(S::Detect),
                f(S::Pass),
                f(S::After),
                s[S::WorldSteps as usize],
            );
            if best.is_none_or(|b| row.0 < b.0) {
                best = Some(row);
            }
        }
        let b = best.unwrap();
        eprintln!(
            "MIN spin {spin}: total {:.2} detect {:.2} pass {:.2} after {:.2} steps {}",
            b.0, b.1, b.2, b.3, b.4
        );
    }
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
#[ignore = "profiling harness"]
fn profile_spin_final() {
    for spin in [9.0, 22.0] {
        let mut world = spinning_scene(spin);
        for _ in 0..240 {
            world.step();
        }
        let mut line = String::new();
        for b in &world.bodies[1..5] {
            let p = b.structure.position[0];
            line += &format!(" ({:.9},{:.9},{:.9})", p.x, p.y, p.z);
        }
        let maxv = world
            .bodies
            .iter()
            .map(|b| b.structure.velocity[0].length())
            .fold(0.0, f64::max);
        eprintln!(
            "FINAL spin {spin}:{line} maxv {maxv:.2e} asleep {}",
            world.bodies.iter().filter(|b| b.sleep.asleep).count()
        );
    }
}

/// A fresh chip born `pen` m inside the slab's top face: its speed and spin per tick.
#[test]
#[ignore = "profiling harness"]
fn profile_born_overlap() {
    use super::step_perf_tests::{fragment, stage};
    for pen in [0.0, 0.0005, 0.002] {
        let mut world = stage();
        let half = DVec3::new(0.04, 0.03, 0.04);
        let at = DVec3::new(-0.22, 0.1105 + half.y - pen, -0.22);
        let i = world.add(fragment(half, 0.05, at));
        let mut line = String::new();
        for tick in 0..8 {
            world.step();
            let s = &world.bodies[i].structure;
            line += &format!(
                "\n  t{tick}: v={:.4} m/s w={:.2} rad/s y={:.6} gap={:?}",
                s.velocity[0].length(),
                s.angular_velocity[0].length(),
                s.position[0].y,
                world.debug_gap(i)
            );
        }
        eprintln!("BORN pen {pen}:{line}");
    }
}

/// Warm-start of a replaced body: the slot's old contact impulses (keyed by body index and
/// 1 cm cell) seed the new, much lighter body that takes the slot (`World::replace`).
#[test]
#[ignore = "profiling harness"]
fn profile_replace_warm() {
    use super::step_perf_tests::fragment;
    for clear in [false, true] {
        let mut world = stage();
        spawn_fragments(&mut world);
        for _ in 0..30 {
            world.step();
        }
        let old = &world.bodies[1].structure;
        let at = DVec3::new(
            old.position[0].x,
            0.1105 + 0.0151 - 0.0001,
            old.position[0].z,
        );
        let warm_before = world.tgs_warm.len();
        // the heavy resting fragment's slot is taken by a 0.2 g chip in the same place
        world.replace(
            1,
            fragment(
                DVec3::new(0.01, 0.01, 0.01).max(DVec3::splat(0.0151)),
                0.0002,
                at,
            ),
        );
        if clear {
            world.tgs_warm.clear();
        }
        let mut line = String::new();
        for tick in 0..4 {
            world.step();
            let s = &world.bodies[1].structure;
            line += &format!(
                "\n  t{tick}: v={:.4} m/s w={:.2} rad/s",
                s.velocity[0].length(),
                s.angular_velocity[0].length()
            );
        }
        eprintln!("WARM clear={clear} entries={warm_before}:{line}");
    }
}
