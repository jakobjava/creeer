//! Contact reduction of many-hull bodies (`detect_reduce.rs`, ADR-0119 phase 2b).

use super::hull::Hull;
use super::shape::{Shape, StaticShape};
use super::*;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use std::sync::Arc;

const DT: f64 = 1.0 / 60.0;
const HALF: f64 = 0.04;

/// A cube hull of half side `HALF` with its bottom face at height `bottom` and centred at (x, z).
fn cube(x: f64, z: f64, bottom: f64) -> Hull {
    let mut corners = Vec::new();
    for dx in [-HALF, HALF] {
        for dy in [0.0, 2.0 * HALF] {
            for dz in [-HALF, HALF] {
                corners.push(DVec3::new(x + dx, bottom + dy, z + dz));
            }
        }
    }
    let (hull, centre) = Hull::new(&corners).expect("a cube");
    hull.about(-centre)
}

/// A body of 3 x 3 cubes (gaps between them) whose bottoms are at `bottoms[k]`, on a bench.
fn grid(bottoms: [f64; 9], lift: f64) -> World {
    let mut world = World::new(DT);
    world.static_friction = 0.6;
    world.statics.push(StaticShape::Box {
        center: DVec3::new(0.0, -0.05, 0.0),
        rotation: DQuat::IDENTITY,
        half: DVec3::new(2.0, 0.05, 2.0),
    });
    let spots: Vec<(f64, f64)> = (0..9)
        .map(|k| (0.12 * f64::from(k % 3 - 1), 0.12 * f64::from(k / 3 - 1)))
        .collect();
    let mut hulls = spots.iter().zip(bottoms).map(|(&(x, z), b)| cube(x, z, b));
    let first = hulls.next().expect("a cube");
    let mut body = Body::rigid_with(
        Shape::Hull(Arc::new(first)),
        5.0,
        DMat3::from_diagonal(DVec3::splat(0.05)),
        DVec3::new(0.0, lift, 0.0),
        DT,
    );
    body.shapes
        .extend(hulls.map(|h| (0, Shape::Hull(Arc::new(h)))));
    body.friction = 0.6;
    world.add(body);
    world
}

fn on_bench() -> World {
    grid([0.0; 9], 0.0005)
}

#[test]
fn flush_faces_on_a_bench_press_as_one_patch() {
    let world = on_bench();
    let found = world.detect();
    // Nine cubes' bottom faces: one patch of four contacts, none else (the sides face away).
    assert_eq!(found.len(), 4, "contacts {}", found.len());
    let corners: Vec<DVec3> = found.iter().map(|f| f.3.point_a).collect();
    // The patch's rectangle covers every cube's bottom (the support polygon is the grid's).
    for (x, z) in [(-0.16, -0.16), (0.16, 0.16), (-0.16, 0.16), (0.16, -0.16)] {
        let p = DVec3::new(x, corners[0].y, z);
        assert!(
            corners.iter().any(|c| (*c - p).length() < 1e-9),
            "a corner of the grid {p:?} is a corner of the patch {corners:?}"
        );
    }
}

#[test]
fn faces_not_flush_with_the_rest_are_not_merged() {
    // Four cubes 3 mm lower than the rest (both planes within the margin): each plane
    // merges into its own patch (4 and 5 faces), never into one.
    let mut bottoms = [0.0; 9];
    for b in bottoms.iter_mut().take(4) {
        *b = -0.003;
    }
    let world = grid(bottoms, 0.0035);
    let found = world.detect();
    #[allow(clippy::cast_possible_truncation)] // micrometres of a few millimetres
    let planes: std::collections::BTreeSet<i64> = found
        .iter()
        .map(|f| (f.3.point_a.y * 1.0e6).round() as i64)
        .collect();
    assert_eq!(planes.len(), 2, "two planes of contact: {planes:?}");
    assert_eq!(found.len(), 8, "one patch per plane: {}", found.len());
}

#[test]
fn a_few_faces_press_as_they_always_did() {
    // Three cubes (under the merge's minimum) keep their own patches.
    let mut world = on_bench();
    world.bodies[0].shapes.truncate(3);
    assert_eq!(world.detect().len(), 12);
}

#[test]
fn the_merged_support_holds_the_body_up_at_rest() {
    let mut world = grid([0.0; 9], 0.01);
    for _ in 0..240 {
        world.step();
    }
    let s = &world.bodies[0].structure;
    assert!(
        s.position[0].y.abs() < 2.0e-3 && s.position[0].y > -1.0e-3,
        "rests on its bottoms: y = {}",
        s.position[0].y
    );
    assert!(s.velocity[0].length() < 1e-4 && s.angular_velocity[0].length() < 1e-3);
}

#[test]
fn a_body_resting_on_its_edge_over_the_support_polygon_does_not_tip() {
    // The centre of mass over the grid's rim: still held (the polygon's corners carry it),
    // as with the nine separate patches.
    let mut world = grid([0.0; 9], 0.0005);
    world.bodies[0].structure.position[0].x = 0.0;
    let before = world.bodies[0].structure.position[0];
    for _ in 0..120 {
        world.step();
    }
    let drift = (world.bodies[0].structure.position[0] - before).length();
    assert!(
        drift < 2.0e-3,
        "a body at rest on its bench drifted {drift} m"
    );
}
