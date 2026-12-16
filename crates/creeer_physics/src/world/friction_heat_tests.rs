//! Friction heat books (ADR-0065 addendum): a sliding contact's dissipated work is drained
//! from the world, and a resting one books nothing. Energy balance: the heat drained over
//! a slide equals the mechanical energy the slide lost.

use super::shape::{Shape, StaticShape};
use super::*;
use creeer_math::det;

const DT: f64 = 1.0 / 60.0;

/// A 100 kg box, 1 m tall (wide enough not to tip), on a plane tilted `degrees` with friction `mu`, set down at rest.
fn on_plane(degrees: f64, mu: f64) -> World {
    let (sin, cos) = det::sin_cos(degrees.to_radians());
    let normal = DVec3::new(-sin, cos, 0.0);
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal,
        offset: 0.0,
    });
    world.static_friction = mu;
    let half = DVec3::new(0.6, 0.5, 0.3);
    let mut body = Body::rigid(Shape::Box { half }, 100.0, normal * half.y, DT);
    body.structure.orientation[0] = rotation(DVec3::Z, degrees.to_radians());
    body.friction = mu;
    world.add(body);
    world
}

/// Sums and clears the drained friction heat (J).
fn drain_total(world: &mut World) -> f64 {
    world.drain_friction_heat().map(|(_, _, q)| q).sum()
}

#[test]
fn a_sliding_block_books_the_energy_it_loses() {
    let mut world = on_plane(40.0, 0.3);
    let e0 = world.energy();
    let mut booked = 0.0;
    for _ in 0..120 {
        world.step();
        booked += drain_total(&mut world);
    }
    let lost = e0 - world.energy();
    assert!(booked > 100.0, "booked {booked} J");
    assert!(
        (booked / lost - 1.0).abs() < 0.05,
        "booked {booked} J for {lost} J lost"
    );
}

#[test]
fn a_resting_block_books_nothing() {
    let mut world = on_plane(20.0, 0.6);
    // The landing slides briefly (a transient, booked); only the settled rest is checked.
    for _ in 0..60 {
        world.step();
        drain_total(&mut world);
    }
    let mut booked = 0.0;
    for _ in 0..120 {
        world.step();
        booked += drain_total(&mut world);
    }
    assert!(booked < 1e-3, "resting block booked {booked} J");
}
