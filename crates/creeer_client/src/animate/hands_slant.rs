//! A handle held slantwise (ADR-0138), as a knife's is: from the heel of the palm, under the last
//! three fingers, out over the index finger's root. What it holds goes on nearly as the forearm
//! does, where a handle square across the fist (a hammer's) stands off it like a branch.

use super::{Bends, FINGER, Hand, HandShape, distance_to_line};
use creeer_math::Frame64;
use creeer_math::det;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// How far from square across the palm it lies (rad: 35 degrees).
const SLANT: f64 = 0.61;
/// From the knuckles' middle to the index finger's (m): there it lies at the fingers' roots, as
/// a square one does all along.
const INDEX: f64 = 0.03;
/// How much farther back there than a square one (m): it goes on forwards over the index finger,
/// which else has no room to close (it pointed out along the blade).
const BACK: f64 = 0.014;
/// How far back from the handle's middle the hand has it (m): the butt ends in the palm's heel, and
/// the blade is seen past the hand.
const BUTT: f64 = 0.02;

/// How far its butt stands off the palm, on the pads of its heel (rad: 9 degrees).
const OFF: f64 = 0.15;

/// The frame it is held by: its origin on the handle's axis amid the fingers, +y along it out
/// past the index finger, +z as nearly down the hand as that leaves. (`knuckles`, `palm`,
/// `across`, `down`: the hand's at rest.)
fn frame(radius: f64, [knuckles, palm, across, down]: [DVec3; 4]) -> Frame64 {
    let across = across.normalize();
    let down = down.reject_from(across).normalize();
    let (sin, cos) = det::sin_cos(SLANT);
    let y = (across * cos + down * sin - palm * OFF).normalize();
    let z = (down * cos - across * sin).reject_from(y).normalize();
    let root = knuckles + across * INDEX - down * (radius + BACK) + palm * (radius + FINGER);
    let turn = DQuat::from_mat3(&DMat3::from_cols(y.cross(z), y, z));
    Frame64::new(root + y * (BUTT - INDEX / cos), turn)
}

impl HandShape {
    pub(super) fn slanted(&self, radius: f64) -> Frame64 {
        frame(radius, [self.knuckles, self.palm, self.across, self.down])
    }
}

impl Hand {
    /// Its bends closed on a handle of `radius` (m) that lies so.
    pub(super) fn slanting(&self, radius: f64) -> Bends {
        let held = frame(radius, [self.knuckles, self.palm, self.across, self.down]);
        let (at, along) = (held.position, held.rotation * DVec3::Y);
        let reach = radius + FINGER;
        let fingers = [1, 2, 3, 4].map(|k| {
            self.closed(k, |p, i| {
                distance_to_line(p[i], p[i + 1], at, along) <= reach
            })
        });
        let apart = |p: DVec3| (p - at).reject_from(along).length() - radius;
        Bends::new(fingers, self.thumb_on(&apart, &self.laid(&fingers)))
    }
}

#[cfg(test)]
#[path = "hands_slant_tests.rs"]
mod tests;
