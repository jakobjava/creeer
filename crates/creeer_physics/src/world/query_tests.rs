//! An impulse moves a body's point as its effective mass says.

use super::*;
use crate::world::Body;
use crate::world::shape::Shape;

const DT: f64 = 1.0 / 60.0;

#[test]
fn a_struck_point_moves_by_the_impulse_over_its_effective_mass() {
    let mut world = World::new(DT);
    let half = DVec3::new(0.5, 0.3, 0.2);
    let i = world.add(Body::rigid(Shape::Box { half }, 50.0, DVec3::ZERO, DT));
    // At its centre: its whole mass.
    assert!((world.effective_mass(i, 0, DVec3::ZERO, DVec3::X) - 50.0).abs() < 1e-9);
    // 0.3 m up, along x: turned too (I_zz = m(4h_x² + 4h_y²)/12).
    let point = DVec3::Y * 0.3;
    let izz = 50.0 * (4.0 * 0.25 + 4.0 * 0.09) / 12.0;
    let want = 1.0 / (1.0 / 50.0 + 0.09 / izz);
    let m = world.effective_mass(i, 0, point, DVec3::X);
    assert!((m - want).abs() < 1e-9, "{m} against {want}");
    // Struck there: the point's speed along x is the impulse over that mass.
    world.apply_impulse(i, 0, DVec3::X * 10.0, point);
    let s = &world.bodies[i].structure;
    let v = s.velocity[0] + s.angular_velocity[0].cross(point - s.position[0]);
    assert!(
        (v.x - 10.0 / m).abs() < 1e-9,
        "{} against {}",
        v.x,
        10.0 / m
    );
}

#[test]
fn directed_body_query_matches_full_contact_search() {
    let mut world = World::new(DT);
    let half = DVec3::splat(0.5);
    for (i, x) in [0.0, 1.0, 2.003, 2.7, 4.0].into_iter().enumerate() {
        let shape = if i < 3 {
            Shape::Box { half }
        } else {
            Shape::Sphere { radius: 0.5 }
        };
        world.add(Body::rigid(shape, 2.0, DVec3::X * x, DT));
    }
    for margin in [0.0, 0.001, 0.004] {
        for a in 0..world.bodies.len() {
            let all = world.touching(a, margin);
            for b in 0..world.bodies.len() {
                let expected = all.iter().any(|t| t.other.is_some_and(|(i, _)| i == b));
                assert_eq!(
                    world.touches_body(a, b, margin),
                    expected,
                    "{a} to {b} at {margin}"
                );
            }
        }
    }
}

/// A board on another, one end of it raised, touches it along its lower edge and is told to touch
/// there, not in the middle of both; flat on it, in the middle.
#[test]
fn a_raised_board_touches_where_its_edge_is() {
    use creeer_math::{det, glam::DQuat};
    let half = DVec3::new(0.24, 0.0125, 0.11);
    let at = |tilt: f64| {
        let mut world = World::new(DT);
        world.add(Body::rigid(Shape::Box { half }, 1.0, DVec3::ZERO, DT));
        // Its lower edge at x = 0.24, a millimetre over the other's top.
        let (sin, cos) = det::sin_cos(tilt);
        let to_edge = DVec3::new(0.24 * cos - 0.0125 * sin, -0.24 * sin - 0.0125 * cos, 0.0);
        let middle = DVec3::new(0.24, 0.0135, 0.0) - to_edge;
        let k = world.add(Body::rigid(Shape::Box { half }, 1.0, middle, DT));
        world.bodies[k].structure.orientation[0] = DQuat::from_rotation_z(-tilt);
        let touches = world.touching(k, 0.03);
        assert_eq!(touches.len(), 1, "{touches:?}");
        assert!((touches[0].gap - 0.001).abs() < 1e-6, "{touches:?}");
        touches[0].point
    };
    let edge = at(0.35);
    assert!(edge.x > 0.19 && edge.x < 0.241, "{edge}");
    assert!(at(0.0).x.abs() < 1e-9);
}
