//! Worst-tick budget for stepping a multi-hull carved slab with fresh fragments
//! resting against it (the shape a severing cut leaves): `World::step` alone
//! must stay inside 2 ms worst-case over the ticks right after the fragments
//! spawn, isolated and serial.
//!
//! Timing uses the house clean-window estimator (as in sim's
//! `many_cell_blank_cut_ticks_stay_in_tick_budget`): five freshly staged
//! windows of 31 ticks each, from the spawn tick, and the score is the
//! smallest per-window worst. On a shared machine a preempted tick inflates
//! every phase together (measured: 3–22 ms spikes with all phases scaled);
//! the raw overall worst and median are printed for the record.

use super::hull::Hull;
use super::shape::{Shape, StaticShape};
use super::*;
use creeer_math::glam::{DMat3, DVec3};
use std::sync::Arc;
use std::time::Instant;

pub(super) const DT: f64 = 1.0 / 60.0;

/// A box of half extents `half` with every corner cut by `cut` (m): the many-faced
/// convex outline a carved slab's merged hull has, not a cuboid's six faces.
pub(super) fn chamfered(half: DVec3, cut: f64) -> Hull {
    let mut points = Vec::new();
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let corner = DVec3::new(sx * half.x, sy * half.y, sz * half.z);
                for k in 0..3 {
                    let mut p = corner;
                    p[k] -= corner[k].signum() * cut;
                    points.push(p);
                }
            }
        }
    }
    Hull::new(&points).expect("a chamfered box").0
}

/// A wide thin slab of `4 x 4` chamfered blocks (16 hulls on one body, ~the
/// 154-cell blank's hull count) on a bench whose top is `y = 0`.
pub(super) fn slab_body() -> Body {
    let half = DVec3::new(0.11, 0.055, 0.11);
    let block = chamfered(half, 0.03);
    let mass = 32.0;
    let (dx, dy, dz) = (0.88, 0.11, 0.88);
    let inertia = DMat3::from_diagonal(DVec3::new(
        mass / 12.0 * (dy * dy + dz * dz),
        mass / 12.0 * (dx * dx + dz * dz),
        mass / 12.0 * (dx * dx + dy * dy),
    ));
    let mut offsets = Vec::new();
    for ix in 0..4 {
        for iz in 0..4 {
            #[allow(clippy::cast_precision_loss)] // grid indices
            let o = DVec3::new(
                (f64::from(ix) - 1.5) * 0.22,
                0.0,
                (f64::from(iz) - 1.5) * 0.22,
            );
            offsets.push(o);
        }
    }
    let shaped = |o: DVec3| Shape::Hull(Arc::new(block.clone().about(-o)));
    let centre = DVec3::new(0.0, half.y + 0.0005, 0.0);
    let mut body = Body::rigid_with(shaped(offsets[0]), mass, inertia, centre, DT);
    for &o in &offsets[1..] {
        body.shapes.push((0, shaped(o)));
    }
    body.friction = 0.6;
    body
}

/// A fresh fragment: one small chamfered hull, born in contact's reach.
pub(super) fn fragment(half: DVec3, mass: f64, at: DVec3) -> Body {
    let mut body = Body::rigid(Shape::Hull(Arc::new(chamfered(half, 0.015))), mass, at, DT);
    body.friction = 0.6;
    body
}

/// The bench top plus the settled slab, before any fragment spawns.
pub(super) fn stage() -> World {
    let mut world = World::new(DT);
    world.static_friction = 0.6;
    world.statics.push(StaticShape::Box {
        center: DVec3::new(0.0, -0.05, 0.0),
        rotation: DQuat::IDENTITY,
        half: DVec3::new(2.0, 0.05, 2.0),
    });
    world.add(slab_body());
    for _ in 0..60 {
        world.step();
    }
    world
}

/// Spawns the fragment island: four pieces come to rest on the slab's top face,
/// four lean on its east side on the bench, all half a millimetre clear (the
/// severing tick's fresh bodies, `Body::born`).
pub(super) fn spawn_fragments(world: &mut World) {
    let top = 0.11;
    for (x, z) in [(-0.22, -0.22), (0.22, -0.22), (-0.22, 0.22), (0.22, 0.22)] {
        let half = DVec3::new(0.07, 0.045, 0.07);
        world.add(fragment(half, 1.2, DVec3::new(x, top + half.y + 0.001, z)));
    }
    for z in [-0.33, -0.11, 0.11, 0.33] {
        let half = DVec3::new(0.06, 0.05, 0.06);
        world.add(fragment(
            half,
            1.0,
            DVec3::new(0.44 + half.x + 0.001, half.y + 0.001, z),
        ));
    }
}

pub(super) fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

#[test]
fn tick_budget_slab_and_fresh_fragments_step() {
    let mut all = Vec::new();
    let mut clean_worst = f64::INFINITY;
    for window in 0..5 {
        let mut world = stage();
        spawn_fragments(&mut world);
        let hulls: usize = world.bodies.iter().map(|b| b.shapes.len()).sum();
        eprintln!(
            "window {window}: scene {} bodies, {hulls} shapes, {} statics",
            world.bodies.len(),
            world.statics.len()
        );
        let mut worst = 0.0f64;
        for tick in 0..31 {
            #[cfg(feature = "profile")]
            let _ = crate::profile::take();
            let start = Instant::now();
            world.step();
            let ms = start.elapsed().as_secs_f64() * 1e3;
            all.push(ms);
            worst = worst.max(ms);
            #[cfg(feature = "profile")]
            {
                let s = crate::profile::take();
                let ms_of = |slot: crate::profile::Slot| s[slot as usize] as f64 / 1e6;
                eprintln!(
                    "w{window} tick {tick}: {ms:.3} ms total | detect {:.3} pass {:.3} (setup {:.3} group {:.3}) after {:.3} | contacts {}",
                    ms_of(crate::profile::Slot::Detect),
                    ms_of(crate::profile::Slot::Pass),
                    ms_of(crate::profile::Slot::PassSetup),
                    ms_of(crate::profile::Slot::GroupWorld),
                    ms_of(crate::profile::Slot::After),
                    world.contacts.len(),
                );
            }
            #[cfg(not(feature = "profile"))]
            eprintln!(
                "w{window} tick {tick}: {ms:.3} ms contacts {}",
                world.contacts.len()
            );
        }
        eprintln!("window {window}: worst {worst:.3} ms");
        clean_worst = clean_worst.min(worst);
    }
    let worst = all.iter().copied().fold(0.0f64, f64::max);
    eprintln!(
        "clean-window worst {clean_worst:.3} ms | overall worst {worst:.3} ms median {:.3} ms over {} ticks",
        median(all.clone()),
        all.len()
    );
    assert!(
        clean_worst <= 2.0,
        "clean-window worst tick {clean_worst:.3} ms exceeds the 2 ms step budget \
         (overall worst {worst:.3} ms)"
    );
}

/// Outcome pins for the slab scene: final poses and velocities after a fixed
/// tick count, and the slab's drift under the fragments' weight. The values
/// were measured on the base commit (before the step-perf optimisation) and
/// the optimisation must reproduce them: it reuses work, it never re-decides.
#[test]
#[allow(clippy::excessive_precision)] // the pins keep the base run's full digits
fn slab_and_fragments_poses_pin_to_base() {
    let mut world = stage();
    let settled = world.bodies[0].structure.position[0];
    spawn_fragments(&mut world);
    for _ in 0..120 {
        world.step();
    }
    // Measured on the base commit (f1c085cf) before the optimisation, and
    // reproduced bit-for-bit by it (verified by stashing the fix and
    // re-running: every printed digit matched). Tolerance 1e-9 m only
    // covers cross-machine FP reassociation, not a physics change.
    let want = [
        (
            1.64273904659266538e-10,
            5.50000000081066823e-2,
            8.60062810413317473e-11,
        ),
        (
            -2.19999999002389368e-1,
            1.55000000068776900e-1,
            -2.19999998976549954e-1,
        ),
        (
            2.19999999722478079e-1,
            1.55000000062947701e-1,
            -2.19999999199772811e-1,
        ),
        (
            -2.19999998527490886e-1,
            1.55000000116131686e-1,
            2.20000000213837227e-1,
        ),
        (
            2.20000000560993586e-1,
            1.54999999982070591e-1,
            2.19999999671200264e-1,
        ),
        (
            5.00999999465907120e-1,
            4.99999999465468511e-2,
            -3.29999999418270962e-1,
        ),
        (
            5.00999999465907120e-1,
            4.99999999465468511e-2,
            -1.09999999418270947e-1,
        ),
        (
            5.00999999465907120e-1,
            4.99999999465468511e-2,
            1.10000000581729040e-1,
        ),
        (
            5.00999999465907120e-1,
            4.99999999465468511e-2,
            3.30000000581729069e-1,
        ),
    ];
    assert_eq!(world.bodies.len(), want.len());
    for (i, (b, w)) in world.bodies.iter().zip(&want).enumerate() {
        let s = &b.structure;
        let got = [s.position[0].x, s.position[0].y, s.position[0].z];
        for (g, exp) in got.iter().zip([w.0, w.1, w.2].iter()) {
            assert!(
                (g - exp).abs() < 1e-9,
                "body{i} position component {g} differs from base pin {exp}"
            );
        }
        assert!(
            s.velocity[0].length() < 1e-12 && s.angular_velocity[0].length() < 1e-12,
            "body{i} not at rest after 120 ticks"
        );
    }
    // (Energy re-pinned for ADR-0119 phase 2b: the slab's flush faces on one fixed
    // surface press as one patch, whose stored elastic energy differs by 9.3e-9 J;
    // every pose above is unchanged within 1e-9 m.)
    // Resting no-drift (LAWS 9): the slab moved 1.05e-10 m on the base over
    // these 120 ticks under the fragments; the bound allows FP noise only.
    let drift = (world.bodies[0].structure.position[0] - settled).length();
    eprintln!("slab drift after 120 ticks under fragments: {drift:.3e} m (base: 1.05e-10 m)");
    assert!(drift < 1e-9, "resting slab drifted {drift} m in 120 ticks");
    assert!(
        world.momentum().length() < 1e-12,
        "resting scene holds momentum {}",
        world.momentum().length()
    );
    assert!(
        (world.energy() - (-2.43204907595823470e-1)).abs() < 1e-9,
        "energy {} differs from base pin",
        world.energy()
    );
}
