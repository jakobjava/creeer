//! Worst-tick budget for stepping a multi-hull carved slab with fresh fragments
//! resting against it (the shape a severing cut leaves): `World::step` alone
//! must stay inside 2 ms worst-case over the ticks right after the fragments
//! spawn, isolated and serial.

use super::hull::Hull;
use super::shape::{Shape, StaticShape};
use super::*;
use creeer_math::glam::{DMat3, DVec3};
use std::sync::Arc;
use std::time::Instant;

const DT: f64 = 1.0 / 60.0;

/// A box of half extents `half` with every corner cut by `cut` (m): the many-faced
/// convex outline a carved slab's merged hull has, not a cuboid's six faces.
fn chamfered(half: DVec3, cut: f64) -> Hull {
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
fn slab_body() -> Body {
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
fn fragment(half: DVec3, mass: f64, at: DVec3) -> Body {
    let mut body = Body::rigid(Shape::Hull(Arc::new(chamfered(half, 0.015))), mass, at, DT);
    body.friction = 0.6;
    body
}

/// The bench top plus the settled slab, before any fragment spawns.
fn stage() -> World {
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
fn spawn_fragments(world: &mut World) {
    let top = 0.11;
    for (x, z) in [(-0.22, -0.22), (0.22, -0.22), (-0.22, 0.22), (0.22, 0.22)] {
        let half = DVec3::new(0.07, 0.045, 0.07);
        world.add(fragment(half, 1.2, DVec3::new(x, top + half.y + 0.001, z)));
    }
    for z in [-0.33, -0.11, 0.11, 0.33] {
        let half = DVec3::new(0.06, 0.05, 0.06);
        world.add(fragment(half, 1.0, DVec3::new(0.44 + half.x + 0.001, half.y + 0.001, z)));
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

#[test]
fn tick_budget_carved_slab_and_fresh_fragments_step() {
    let mut world = stage();
    spawn_fragments(&mut world);
    let hulls: usize = world.bodies.iter().map(|b| b.shapes.len()).sum();
    eprintln!(
        "scene: {} bodies, {hulls} shapes, {} statics",
        world.bodies.len(),
        world.statics.len()
    );
    let mut times = Vec::new();
    for tick in 0..31 {
        #[cfg(feature = "profile")]
        let _ = crate::profile::take();
        let start = Instant::now();
        world.step();
        let ms = start.elapsed().as_secs_f64() * 1e3;
        times.push(ms);
        #[cfg(feature = "profile")]
        {
            let s = crate::profile::take();
            let ms_of = |slot: crate::profile::Slot| s[slot as usize] as f64 / 1e6;
            eprintln!(
                "tick {tick}: {ms:.3} ms total | detect {:.3} pass {:.3} (setup {:.3} group {:.3}) after {:.3} | contacts {}",
                ms_of(crate::profile::Slot::Detect),
                ms_of(crate::profile::Slot::Pass),
                ms_of(crate::profile::Slot::PassSetup),
                ms_of(crate::profile::Slot::GroupWorld),
                ms_of(crate::profile::Slot::After),
                world.contacts.len(),
            );
        }
        #[cfg(not(feature = "profile"))]
        eprintln!("tick {tick}: {ms:.3} ms contacts {}", world.contacts.len());
    }
    let worst = times.iter().copied().fold(0.0f64, f64::max);
    eprintln!("worst {worst:.3} ms median {:.3} ms", median(times.clone()));
    assert!(
        worst <= 2.0,
        "worst tick {worst:.3} ms over 31 ticks exceeds the 2 ms step budget"
    );
}
