//! Support-ray and behind-origin ray tests (split from `tests.rs` for the
//! file-length gate).

use super::*;
use crate::world::hull::Hull;
use crate::world::shape::Shape;
use std::sync::Arc;

const DT: f64 = 1.0 / 60.0;

#[test]
fn a_support_ray_passes_through_the_shape_it_starts_inside() {
    // A character's hips inside a pile piece: the containing box answers a plain
    // ray at 0 (above), but support below the feet is the next surface ahead.
    let half = DVec3::new(0.3, 0.2, 0.4);
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Box {
        center: DVec3::ZERO,
        rotation: DQuat::IDENTITY,
        half,
    });
    world.statics.push(StaticShape::Box {
        center: DVec3::new(2.0, 0.0, 0.0),
        rotation: DQuat::IDENTITY,
        half,
    });
    let inside = DVec3::new(0.1, 0.05, 0.0);
    let through = world
        .support_ray(inside, DVec3::X, 10.0, None)
        .expect("the far box");
    assert!(
        (through.distance - 1.6).abs() < 1e-12,
        "{}",
        through.distance
    );
    assert_eq!(through.normal, DVec3::NEG_X);
    // Outside every shape the two rays agree.
    let outside = DVec3::new(-1.0, 0.0, 0.0);
    let (a, b) = (
        world.ray(outside, DVec3::X, 10.0, None).unwrap(),
        world.support_ray(outside, DVec3::X, 10.0, None).unwrap(),
    );
    assert_eq!((a.distance, a.normal), (b.distance, b.normal));
}

#[test]
fn a_ray_away_from_a_shape_behind_the_origin_misses_it() {
    // Origin outside, shape entirely behind the ray: no hit at 0. (The hull
    // answered Some((0, +X)) here: its inside branch never required the exit
    // parameter `far` to reach the origin.)
    let half = DVec3::new(0.3, 0.2, 0.4);
    let behind = DVec3::new(-0.5, 0.0, 0.0);
    for shape in [
        Shape::Hull(Arc::new(Hull::cuboid(half))),
        Shape::Box { half },
        Shape::Sphere { radius: 0.3 },
    ] {
        assert_eq!(
            shape.ray(behind, DQuat::IDENTITY, DVec3::ZERO, DVec3::X),
            None,
            "{shape:?} behind the origin answered"
        );
    }
    // A fixed cylinder behind the origin likewise.
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Cylinder {
        center: behind,
        rotation: DQuat::IDENTITY,
        radius: 0.3,
        length: 1.0,
    });
    assert!(world.ray(DVec3::ZERO, DVec3::X, 10.0, None).is_none());
    // Genuinely inside still answers at 0 for a plain ray (far >= 0 ahead).
    let hull = Shape::Hull(Arc::new(Hull::cuboid(half)));
    let (t, _) = hull
        .ray(
            DVec3::ZERO,
            DQuat::IDENTITY,
            DVec3::new(0.1, 0.05, 0.0),
            DVec3::X,
        )
        .expect("inside answers");
    assert_eq!(t, 0.0);
}
