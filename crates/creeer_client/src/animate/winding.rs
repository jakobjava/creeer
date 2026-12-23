//! An upper arm: how far a person's goes and turns, and as its skin follows it (`people_skin.rs`): where a point lies along it, and the
//! frame that goes with it but does not turn about it.

use super::skeleton::{ELBOW, SHOULDER, bend_and_turn};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// An upper arm at rest.
#[derive(Clone, Copy, Debug)]
pub struct Upper {
    segment: usize,
    shoulder: DVec3,
    elbow: DVec3,
}

impl Upper {
    /// The right one (0) or the left (1).
    pub fn of(side: usize) -> Self {
        let joints = bones::joints();
        let (segment, _, shoulder) = joints[SHOULDER[side]];
        let elbow = joints[ELBOW[side]].2;
        Self {
            segment,
            shoulder,
            elbow,
        }
    }

    /// Its shoulder and elbow at rest.
    #[cfg(test)]
    pub fn ends(&self) -> [DVec3; 2] {
        [self.shoulder, self.elbow]
    }

    /// How far down it `p` (at rest) is: 0 at the shoulder to 1 at the elbow, smoothly.
    pub fn along(&self, p: DVec3) -> f64 {
        let way = self.elbow - self.shoulder;
        let t = ((p - self.shoulder).dot(way) / way.length_squared()).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Its frame among the drawn `bones` (the ragdoll's order), its turn about itself left out:
    /// swung from hanging to where it is the least way.
    pub fn unturned(&self, bones: &[Frame64]) -> Frame64 {
        let (torso, arm) = (bones[1].rotation, bones[self.segment]);
        let hangs = (self.elbow - self.shoulder).normalize();
        let way = (torso.inverse() * arm.rotation * hangs).normalize();
        let turn = (torso * DQuat::from_rotation_arc(hangs, way)).normalize();
        Frame64::new(
            arm.transform_point(self.shoulder) - turn * self.shoulder,
            turn,
        )
    }
}

/// How a shoulder has its upper arm: how far behind the trunk it points and how far across it,
/// each with the most a person's does (`anatomy.rs`), and how far it is turned about itself, off
/// the least way from hanging to where it is (rad).
#[derive(Clone, Copy, Debug)]
pub struct Shoulder {
    pub behind: (f64, f64),
    pub across: (f64, f64),
    pub turned: f64,
}

impl Shoulder {
    /// The `upper` arm of `side` in the `torso`.
    pub fn of(side: usize, torso: DQuat, upper: DQuat) -> Self {
        let arm = Upper::of(side);
        let hangs = (arm.elbow - arm.shoulder).normalize();
        let rel = (torso.inverse() * upper).normalize();
        let way = (rel * hangs).normalize();
        let least = DQuat::from_rotation_arc(hangs, way);
        let turned = bend_and_turn((least.inverse() * rel).normalize(), hangs).1;
        let asin = |x: f64| creeer_math::det::asin(x.clamp(-1.0, 1.0));
        let raised = creeer_math::det::acos((-way.y).clamp(-1.0, 1.0));
        // (50° behind hanging, 40° out level, hardly at all overhead; 50° across before the
        // trunk, 25° behind it.)
        let behind =
            50.0 - 10.0 * (raised / 1.57).min(1.0) - 30.0 * ((raised - 1.57) / 1.4).max(0.0);
        let back = way.z < 0.0 && way.y < 0.0;
        let across = if back { 25.0f64 } else { 50.0 };
        let out = if side == 0 { -way.x } else { way.x };
        Self {
            behind: (asin(-way.z), behind.to_radians()),
            across: (asin(-out), across.to_radians()),
            turned,
        }
    }

    /// How far past a person's it is, all told (rad; from a hair within).
    pub fn past(&self) -> f64 {
        [
            self.behind.0 - self.behind.1,
            self.across.0 - self.across.1,
            self.turned.abs() - std::f64::consts::FRAC_PI_2,
        ]
        .map(|past| (past + 0.03).max(0.0))
        .iter()
        .sum()
    }
}
