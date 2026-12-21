//! A pending speculative bounce fires only while the body is still closing on the surface.

use super::TgsBody;
use super::contact::{FLAG_JT_NONZERO, Report, TgsContacts, clamp_friction};
use crate::world::{Body, shape::Shape};
use creeer_math::glam::DVec3;

/// A ball 1.5 mm above the plane, carrying a pending bounce from a predicted hit,
/// with the contact at `vy`: separating, the pending bounce must not fire (it would
/// launch the ball from a surface it never reached); still closing, it must.
fn contact_at(vy: f64) -> (TgsContacts, Vec<TgsBody>) {
    let mut body = Body::rigid(
        Shape::Sphere { radius: 0.3 },
        2.0,
        DVec3::new(0.0, 0.3015, 0.0),
        1.0 / 60.0,
    );
    body.structure.velocity[0] = DVec3::new(0.0, vy, 0.0);
    let tb = vec![TgsBody::from_body(&body)];
    let mut c = TgsContacts::with_capacity(1);
    c.push(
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
    c.cold[0].pending_bounce = 3.0;
    (c, tb)
}

#[test]
fn pending_bounce_clears_when_no_longer_closing() {
    let (mut c, tb) = contact_at(0.5);
    c.prepare_substep(0, &tb, 1.0 / 240.0, false);
    assert!(
        c.normal[0].vel_bias <= 0.0,
        "separating body given bounce bias {}",
        c.normal[0].vel_bias
    );
    assert_eq!(
        c.cold[0].pending_bounce, 0.0,
        "the pending bounce was not cleared"
    );
    let (mut c, tb) = contact_at(-0.5);
    c.prepare_substep(0, &tb, 1.0 / 240.0, false);
    assert!(
        (c.normal[0].vel_bias - 0.8 * 3.0).abs() < 1e-12,
        "still-closing body lost its bounce: {}",
        c.normal[0].vel_bias
    );
}

/// A contact at rest with friction `mu`, for the direct `clamp_friction` cases.
fn friction_contact() -> (TgsContacts, Vec<TgsBody>) {
    let body = Body::rigid(
        Shape::Sphere { radius: 0.3 },
        2.0,
        DVec3::new(0.0, 0.3, 0.0),
        1.0 / 60.0,
    );
    let tb = vec![TgsBody::from_body(&body)];
    let mut c = TgsContacts::with_capacity(1);
    c.push(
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
        (0.5, 0.0),
        Report::Single(0),
    );
    (c, tb)
}

/// `clamp_friction` directly (the #15 regression test asserts only joint point
/// velocity): friction solved against a larger normal impulse is pulled back to
/// the final cap, friction already under the cap is untouched, and a vanished
/// normal impulse leaves no friction at all.
#[test]
fn clamp_friction_caps_at_the_final_normal_impulse() {
    // Above the cap: mu*jn = 0.5*2 = 1, |jt| = 3 along t1 -> clamped to 1.
    let (mut c, mut tb) = friction_contact();
    c.normal[0].jn = 2.0;
    c.friction[0].jt1 = 3.0;
    c.normal[0].flags |= FLAG_JT_NONZERO;
    clamp_friction(&mut c.normal[0], &mut c.friction[0], &mut tb);
    assert!(
        (c.friction[0].jt1 - 1.0).abs() < 1e-12,
        "jt1 {}",
        c.friction[0].jt1
    );
    assert_eq!(c.friction[0].jt2, 0.0);
    assert!(
        tb[0].vel.length_squared() > 0.0,
        "the undo impulse was not applied to the body"
    );
    // Below the cap: untouched, body unmoved.
    let (mut c, mut tb) = friction_contact();
    c.normal[0].jn = 2.0;
    c.friction[0].jt1 = 0.4;
    c.normal[0].flags |= FLAG_JT_NONZERO;
    clamp_friction(&mut c.normal[0], &mut c.friction[0], &mut tb);
    assert_eq!(c.friction[0].jt1, 0.4);
    assert_eq!(tb[0].vel, DVec3::ZERO);
    // No normal impulse: no friction can stand.
    let (mut c, mut tb) = friction_contact();
    c.normal[0].jn = 0.0;
    c.friction[0].jt1 = 3.0;
    c.friction[0].jt2 = -4.0;
    c.normal[0].flags |= FLAG_JT_NONZERO;
    clamp_friction(&mut c.normal[0], &mut c.friction[0], &mut tb);
    assert_eq!(
        (c.friction[0].jt1, c.friction[0].jt2),
        (0.0, 0.0),
        "positive friction on zero normal"
    );
}
