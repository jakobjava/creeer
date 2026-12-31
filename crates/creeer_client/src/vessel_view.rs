//! Vessels as they are seen from above, open, with what is in them; and what runs out of one
//! (ADR-0168).

use crate::part_view::{Form, Made, Thing};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::{Hollow, Pouring};

/// A stream is drawn in so many lengths, and no thinner than this (m).
const LENGTHS: u32 = 7;
const THINNEST: f64 = 0.0012;
/// It falls so (m/s²).
const PULL: f64 = 9.8;
/// A puddle's depth (m), as it sets (`creeer_server`'s `pour_spill.rs`).
const DEEP: f64 = 0.006;

fn thing(centre: DVec3, turn: DQuat, form: Form, made: Made) -> Thing {
    Thing {
        centre,
        turn,
        form,
        made,
        key: 0,
        age: (0.0, 0.0),
        mass: 0.0,
    }
}

fn hot(colour: [u8; 3], kelvin: f64) -> Made {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped
    let kelvin = kelvin.clamp(0.0, 6000.0) as u16;
    Made::Hot(colour, kelvin)
}

/// A vessel of `half` extents and `colour` at `p` turned `q`, with what is in it, up to where that
/// stands.
pub fn vessel(
    out: &mut Vec<Thing>,
    (p, q): (DVec3, DQuat),
    half: DVec3,
    colour: [u8; 3],
    hollow: &Hollow,
) {
    let form = Form::Vessel(half, hollow.wall);
    out.push(thing(p, q, form, Made::Colour(colour)));
    if hollow.full > 0.0 {
        let floor = hollow.wall - half.y;
        out.push(thing(
            p + q * DVec3::Y * (floor + 0.5 * hollow.full),
            q,
            Form::Block(DVec3::new(
                half.x - hollow.wall,
                0.5 * hollow.full,
                half.z - hollow.wall,
            )),
            hot(hollow.colour, hollow.kelvin),
        ));
    }
}

/// A vessel's floor and four walls (each its middle and half extents about the vessel's): for
/// where it has no mesh of its own.
pub fn walls(half: DVec3, wall: f64) -> [(DVec3, DVec3); 5] {
    let w = 0.5 * wall;
    let long = DVec3::new(w, half.y - w, half.z);
    let short = DVec3::new(half.x - wall, half.y - w, w);
    [
        (DVec3::Y * (w - half.y), DVec3::new(half.x, w, half.z)),
        (DVec3::new(w - half.x, w, 0.0), long),
        (DVec3::new(half.x - w, w, 0.0), long),
        (DVec3::new(0.0, w, w - half.z), short),
        (DVec3::new(0.0, w, half.z - w), short),
    ]
}

/// What runs out of a vessel: as thick as so much is at the speed it falls with there, and round
/// where it lands, the puddle it makes.
pub fn stream(out: &mut Vec<Thing>, s: &Pouring) {
    let made = hot(s.colour, s.kelvin);
    let up = s.from.normalize_or(DVec3::Y);
    let fall = (s.from - s.to).dot(up);
    if fall > 0.0 && s.m3_s > 0.0 {
        let time = (2.0 * fall / PULL).sqrt();
        let level = (s.to - s.from).reject_from(up);
        let at = |t: f64| s.from + level * (t / time) - up * (0.5 * PULL * t * t);
        for n in 0..LENGTHS {
            let part = |n: u32| time * f64::from(n) / f64::from(LENGTHS);
            let (a, b) = (at(part(n)), at(part(n + 1)));
            let speed = (b - a).length() / (part(n + 1) - part(n));
            let radius = (s.m3_s / (std::f64::consts::PI * speed.max(0.05))).sqrt();
            let along = (b - a).normalize_or(up);
            out.push(thing(
                (a + b) * 0.5,
                DQuat::from_rotation_arc(DVec3::X, along),
                Form::Rod {
                    radius: radius.max(THINNEST),
                    length: (b - a).length() + 0.5 * radius,
                    taper: 1.0,
                },
                made,
            ));
        }
    }
    if s.puddle > 0.0 {
        out.push(thing(
            s.to + up * (0.5 * DEEP),
            DQuat::from_rotation_arc(DVec3::X, up),
            Form::Rod {
                radius: s.puddle,
                length: DEEP,
                taper: 1.0,
            },
            made,
        ));
    }
}
