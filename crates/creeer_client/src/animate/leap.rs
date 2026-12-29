//! A jump (ADR-0141): the legs through a flight, and the hips giving on the legs that land. From
//! standing, the toes leave last, the knees come up unevenly and the feet reach down again; going,
//! it is one long stride: the leg that pushed off trails, the other leads and lands, and the run
//! goes on from it. (Both ankles drawn up alike by 12 cm and set down flat, the body stopping dead,
//! was a doll lifted and put down: the user, 2026-12-24.)

use super::feet::{self, Foot};
use super::pose::Ankles;
use super::{gait::Gait, skeleton};
use creeer_math::Frame64;
use creeer_math::det;
use creeer_math::glam::DVec3;
use creeer_sim::character::{JUMP_SPEED, bones};

/// The speed ahead from which a jump is a stride (m/s): a slow run's.
const STRIDES: f64 = 2.5;
/// How fast the hips give and come back (1/s, critically damped): landing from a jump's speed they
/// sink 0.051 m, the knees to some 40°, and stand again in 0.3 s. They go on down as fast as the
/// body fell; what falls faster than this (m/s) is not caught by the legs alone.
const GIVES: f64 = 20.0;
const CAUGHT: f64 = 4.0;
/// How far the trunk bends over the hips giving (rad a metre).
const BENDS: f64 = 1.6;

/// A flight, and the landing after it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Leap {
    /// How fast it rises (m/s), as a body falling freely from its leap.
    pub flight: f64,
    /// The leg that goes ahead, and how far the jump is a stride (0 standing, 1 running).
    pub lead: usize,
    pub split: f64,
    /// How far the hips have given (m), and how fast they go on to (m/s).
    give: (f64, f64),
}

/// A leg in flight (degrees): the thigh ahead of hanging, the knee's bend, the toes down.
type Leg = [f64; 3];
/// Leaving the ground, at the top and landing: the leg ahead and the other, jumping up and
/// jumping on (as a stride's, from toe-off to landing).
const UP: [[Leg; 3]; 2] = [
    [[4.0, 6.0, 40.0], [36.0, 62.0, 30.0], [18.0, 28.0, 10.0]],
    [[0.0, 6.0, 40.0], [20.0, 50.0, 35.0], [8.0, 20.0, 14.0]],
];
const ON: [[Leg; 3]; 2] = [
    [[54.0, 60.0, 0.0], [50.0, 45.0, -5.0], [26.0, 18.0, -12.0]],
    [[-20.0, 25.0, 46.0], [-14.0, 60.0, 50.0], [10.0, 76.0, 38.0]],
];

/// The smooth way through `[a, b, c]` at 0, a half and 1.
pub(super) fn through([a, b, c]: [f64; 3], u: f64) -> f64 {
    a * (1.0 - u) * (1.0 - 2.0 * u) + 4.0 * b * u * (1.0 - u) + c * u * (2.0 * u - 1.0)
}

impl Leap {
    /// Off the ground rising at `climb`, going `ahead` (m/s), `phase` through the stride: the
    /// foot nearest to landing leads, the one on the ground pushes off.
    pub fn leaves(&mut self, climb: f64, ahead: f64, phase: f64) {
        self.flight = climb;
        self.lead = usize::from(phase < 0.5);
        self.split = (ahead / STRIDES).clamp(0.0, 1.0);
        self.give = (0.0, 0.0);
    }

    /// How far through a jump's flight it is: 0 leaving, a half at the top, 1 landing.
    pub fn through(&self) -> f64 {
        0.5 * (1.0 - (self.flight / JUMP_SPEED).clamp(-1.0, 1.0))
    }

    /// Where through the stride the arms are: the leading leg's swing to its landing.
    pub fn phase(&self) -> f64 {
        let landing = if self.lead == 0 { 1.0 } else { 0.5 };
        landing - 0.15 * (1.0 - self.through())
    }

    /// The ankles in flight, the pelvis at `root`.
    pub fn ankles(&self, root: &Frame64, up: DVec3, forward: DVec3) -> Ankles {
        let joints = bones::joints();
        let u = self.through();
        std::array::from_fn(|side| {
            let k = usize::from(side != self.lead);
            let [thigh, knee, toes] = std::array::from_fn(|i| {
                let of = |leg: &[Leg; 3]| through([leg[0][i], leg[1][i], leg[2][i]], u);
                (of(&UP[k]) + (of(&ON[k]) - of(&UP[k])) * self.split).to_radians()
            });
            let at = |j: usize| joints[j].2;
            let (h, m, e) = (
                at(skeleton::HIP[side]),
                at(skeleton::KNEE[side]),
                at(skeleton::ANKLE[side]),
            );
            let way = |angle: f64| {
                let (s, c) = det::sin_cos(angle);
                forward * s - up * c
            };
            let aside = root.rotation * DVec3::X * (e.x - h.x);
            let ankle = root.transform_point(h)
                + aside
                + way(thigh) * (m - h).length()
                + way(thigh - knee) * (e - m).length();
            let (s, c) = det::sin_cos(toes);
            (ankle, up * c + forward * s, forward * c - up * s)
        })
    }

    /// The feet as it comes down going on in a stride of `gait` at `along` (m/s), each foot's place
    /// standing still at `spots` on the ground `level`: the leading one down ahead, the other
    /// swinging; and where through the stride that is. None if it lands to stand.
    pub fn strides(
        &self,
        spots: &[DVec3; 2],
        level: &dyn Fn(DVec3) -> (DVec3, DVec3),
        gait: &Gait,
        (along, forward): (DVec3, DVec3),
    ) -> Option<([Foot; 2], f64)> {
        if self.split < 0.5 {
            return None;
        }
        let stride = along * (2.0 / gait.cadence);
        let passed = feet::passed(gait.duty, gait.running, 1.0);
        let landed = level(spots[self.lead] + stride * passed);
        let other = spots[1 - self.lead];
        // (A walk's other foot would be on the ground still: it swings on from under the body.)
        let since = (0.5 - gait.duty).max(0.0);
        let behind = if since > 0.0 { 0.5 - passed } else { 0.0 };
        let lifted = level(other - stride * behind);
        let aimed = level(other + stride * (0.5 + passed));
        let mut out = [Foot::planted(landed.0, landed.1, forward); 2];
        out[self.lead].duty = gait.duty;
        out[1 - self.lead] = Foot::swinging(lifted, aimed, forward, gait, 0.5 - since);
        #[allow(clippy::cast_precision_loss)] // 0 or 1
        Some((out, 0.5 * self.lead as f64))
    }

    /// Down on the ground: the hips go on down as fast as it fell.
    pub fn lands(&mut self) {
        let fell = (-self.flight).clamp(0.0, CAUGHT);
        self.give = (0.0, fell * (1.0 - 0.5 * self.split));
        self.flight = 0.0;
    }

    /// How far the hips have given `dt` on (m).
    pub fn gives(&mut self, dt: f64) -> f64 {
        let (x, v) = self.give;
        let (c, decay) = (v + GIVES * x, det::exp(-GIVES * dt));
        self.give = ((x + c * dt) * decay, (v - GIVES * c * dt) * decay);
        self.give.0
    }

    /// How far the trunk bends over it (rad).
    pub fn bends(&self) -> f64 {
        BENDS * self.give.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_the_hips_give_and_come_back() {
        let mut leap = Leap {
            flight: -JUMP_SPEED,
            ..Leap::default()
        };
        leap.lands();
        let gave: Vec<f64> = (0..60).map(|_| leap.gives(1.0 / 60.0)).collect();
        let most = gave.iter().copied().fold(0.0, f64::max);
        assert!((0.04..0.07).contains(&most), "{most} m");
        assert!(gave.iter().all(|&g| g >= 0.0) && gave[59] < 0.01);
    }

    #[test]
    fn the_foot_nearest_landing_leads() {
        let mut leap = Leap::default();
        // The right foot just down, the left swinging ahead; and the other way about.
        for (phase, lead) in [(0.2, 1), (0.7, 0)] {
            leap.leaves(JUMP_SPEED, 3.5, phase);
            assert_eq!(leap.lead, lead);
            let ankles = leap.ankles(&Frame64::IDENTITY, DVec3::Y, DVec3::Z);
            assert!(ankles[lead].0.z > ankles[1 - lead].0.z + 0.3);
        }
    }
}
