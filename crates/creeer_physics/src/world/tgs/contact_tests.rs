//! A pending speculative bounce fires only while the body is still closing on the surface.

use super::TgsBody;
use super::contact::{Report, TgsContact};
use crate::world::{Body, shape::Shape};
use creeer_math::glam::DVec3;

/// A ball 1.5 mm above the plane, carrying a pending bounce from a predicted hit,
/// with the contact at `vy`: separating, the pending bounce must not fire (it would
/// launch the ball from a surface it never reached); still closing, it must.
fn contact_at(vy: f64) -> (TgsContact, Vec<TgsBody>) {
    let mut body = Body::rigid(
        Shape::Sphere { radius: 0.3 },
        2.0,
        DVec3::new(0.0, 0.3015, 0.0),
        1.0 / 60.0,
    );
    body.structure.velocity[0] = DVec3::new(0.0, vy, 0.0);
    let tb = vec![TgsBody::from_body(&body)];
    let mut c = TgsContact::new(
        0,
        None,
        DVec3::ZERO,
        DVec3::ZERO,
        DVec3::Y,
        0.3,
        (0.3, 0.0),
        None,
        None,
        0.0,
        false,
        (0.0, 0.8),
        Report::Single(0),
    );
    c.pending_bounce = 3.0;
    (c, tb)
}

#[test]
fn pending_bounce_clears_when_no_longer_closing() {
    let (mut c, tb) = contact_at(0.5);
    c.prepare_substep(&tb, 1.0 / 240.0, false);
    assert!(
        c.vel_bias <= 0.0,
        "separating body given bounce bias {}",
        c.vel_bias
    );
    assert_eq!(c.pending_bounce, 0.0, "the pending bounce was not cleared");
    let (mut c, tb) = contact_at(-0.5);
    c.prepare_substep(&tb, 1.0 / 240.0, false);
    assert!(
        (c.vel_bias - 0.8 * 3.0).abs() < 1e-12,
        "still-closing body lost its bounce: {}",
        c.vel_bias
    );
}
