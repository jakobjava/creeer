//! A wrist and its forearm: how far a person's bend and turn (`arms.rs`, ADR-0128).

use super::arms::{FOREARM, Reached};
use super::skeleton::{about, then};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};

/// The most the wrist bends towards the palm or back, and to either side, and the forearm
/// turns either way from thumb up (rad): 70°, 30° and 80°. (Goniometer norms: 74° and 67°, 29°
/// and 39°; about 80° and 85°.)
pub const WRIST: f64 = 1.22;
pub const SIDEWAYS: f64 = 0.52;
pub const TURN: f64 = 1.40;

/// The hand off the forearm: bent towards the palm (or back), sideways, and turned (rad).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wrist {
    pub bend: f64,
    pub side: f64,
    pub turn: f64,
}

impl Wrist {
    /// How far to the end of its range it is bent, both ways together (1 there): how far round a
    /// wrist goes at ease is an oval, bent all the way it does not go sideways too.
    pub fn share(&self) -> f64 {
        creeer_math::glam::DVec2::new(self.bend / WRIST, self.side / SIDEWAYS).length()
    }

    /// As far this way as its joints go.
    pub fn within(self) -> Self {
        Self {
            bend: self.bend.clamp(-WRIST, WRIST),
            side: self.side.clamp(-SIDEWAYS, SIDEWAYS),
            turn: eased(self.turn, TURN),
        }
    }

    /// On the way to `to`, each joint moved at most `most` (rad): between two places within its
    /// range it stays within it.
    pub fn towards(self, to: Self, most: f64) -> Self {
        let off = (to.bend - self.bend, to.side - self.side);
        let far = off.0.abs().max(off.1.abs());
        let part = if far > most { most / far } else { 1.0 };
        Self {
            bend: self.bend + part * off.0,
            side: self.side + part * off.1,
            turn: self.turn + (to.turn - self.turn).clamp(-most, most),
        }
    }
}

/// A forearm asked to `turn` (rad) past its range: at its end, and past that easing back to none
/// as what is asked comes to face the other way altogether (held at the end of its range, the
/// hand flipped from one end to the other as it went by).
pub fn eased(turn: f64, most: f64) -> f64 {
    let pi = std::f64::consts::PI;
    if turn.abs() <= most {
        turn
    } else {
        most * ((pi - turn.abs()) / (pi - most)).max(0.0) * turn.signum()
    }
}

/// Arm `side`'s hand turned off its forearm no further than a wrist and forearm go (blended
/// between two poses, each within them, it can be past both); `rest` its hold's frame at rest.
pub fn within_range(bones: &mut [Frame64], side: usize, rest: Frame64) {
    let [upper, fore, hand] = [[3, 4, 5], [9, 10, 11]][side];
    let arm = Reached {
        side,
        torso: &Frame64::IDENTITY,
        rest,
        held: rest,
        up: DVec3::Y,
        forward: DVec3::Z,
    };
    let [_, e, w] = arm.joints();
    let along = (w - e).normalize();
    // The forearm as its elbow alone bends it.
    let (elbow, wrist) = (
        bones[fore].transform_point(e),
        bones[fore].transform_point(w),
    );
    let bent = DQuat::from_rotation_arc(
        (bones[upper].rotation * along).normalize(),
        (wrist - elbow).normalize(),
    );
    let turn = (bent * bones[upper].rotation).normalize();
    let straight = Frame64::new(elbow - turn * e, turn);
    let was = arm.wrist(&straight, bones[hand].rotation);
    let now = was.within();
    if was != now {
        let turn = arm.turned(&straight, now);
        let own = DQuat::from_axis_angle(along, FOREARM * now.turn);
        bones[fore] = then(&straight, &about(e, own));
        bones[hand] = Frame64::new(wrist - turn * w, turn);
    }
}
