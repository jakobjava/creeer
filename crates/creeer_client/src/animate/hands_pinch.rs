//! A thin handle held as one holds a pencil (ADR-0134): it lies against the side of the index
//! finger's knuckle and comes out under that finger's pad, the thumb's pad on it from the other
//! side, the middle finger bent under it and the last two curled into the palm.

use super::{Bends, FINGER, Hand};
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// The fingers' bends, from the index (rad): the index reaches out along the handle, the middle
/// one is bent farther, its side under it, the others out of the way.
const BENT: [[f64; 3]; 4] = [
    [0.80, 0.70, 0.25],
    [0.98, 1.00, 0.40],
    [1.10, 1.30, 0.50],
    [1.10, 1.35, 0.50],
];
/// Where along the last bone the index finger's pad is.
const PAD: f64 = 0.6;

/// Where a hand at rest (the model's frame) has a handle held so: a place beside the index
/// finger's knuckle and the way off it, and the index finger's pad so bent and the way it faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pinched {
    pub knuckle: DVec3,
    pub beside: DVec3,
    pub pad: DVec3,
    pub faces: DVec3,
}

impl Pinched {
    /// The frame a handle of `radius` (m) is held by: its origin on the handle's axis under the
    /// pad, +y along it to its working end, +z as nearly `down` the hand as that leaves.
    pub fn frame(&self, radius: f64, down: DVec3) -> Frame64 {
        let at = self.pad + self.faces * radius;
        let y = (at - self.knuckle - self.beside * radius).normalize();
        let z = down.reject_from(y).normalize();
        let turn = DMat3::from_cols(y.cross(z), y, z);
        Frame64::new(at, DQuat::from_mat3(&turn))
    }
}

impl Hand {
    /// Where it holds a handle so.
    pub(super) fn pinched(&self) -> Pinched {
        let digit = &self.digits[1];
        let bones = digit.bones(Frame64::IDENTITY, BENT[0]);
        let [_, _, last, tip] = digit.points(BENT[0], digit.tip());
        let faces = (bones[2].rotation * digit.axes[2]).cross((tip - last).normalize());
        Pinched {
            knuckle: digit.heads[0] + self.across * FINGER,
            beside: self.across,
            pad: last.lerp(tip, PAD) + faces * FINGER,
            faces,
        }
    }

    /// Its bends holding a handle of `radius` (m) so.
    pub(super) fn pinching(&self, radius: f64) -> Bends {
        let held = self.pinched().frame(radius, self.down);
        let along = held.rotation * DVec3::Y;
        let apart = |p: DVec3| (p - held.position).reject_from(along).length() - radius;
        Bends::new(BENT, self.thumb_on(&apart, &self.laid(&BENT)))
    }
}
