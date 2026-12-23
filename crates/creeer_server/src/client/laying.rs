//! The way a hand lays a tool down (ADR-0129): up from where it hangs, over, and down on its flat
//! side, at a hand's pace. (Pulled straight there, a saw caught under the bench's edge from the
//! hip, or came at 4 m/s, struck and was thrown to the ground; 2026-12-23.)

use creeer_math::glam::{DQuat, DVec3};

/// How fast the hand goes (m/s), and how high over its place a tool comes there (m, beyond its
/// own reach as it hangs, and lying flat).
const PACE: f64 = 1.3;
/// How fast it is set down (m/s): put, not dropped.
const SETS: f64 = 0.4;
const CLEAR: f64 = 0.04;
const DOWN_FROM: f64 = 0.10;
/// How near the body it is lifted (m, off its middle).
const CLOSE: f64 = 0.35;

/// A tool being laid down: where its middle was, off the body's (m), how it was turned, how far
/// it reaches from its middle as it hangs (m), and for how long it has been on its way (s).
#[derive(Clone, Copy, Debug)]
pub struct Laying {
    pub from: DVec3,
    pub hung: DQuat,
    pub reach: f64,
    pub time: f64,
}

impl Laying {
    /// Where its middle is by now on its way to `spot` (off the body's middle) and how it is
    /// turned, to lie turned `flat`; and how long it has been there (s, negative before).
    pub fn now(&self, spot: DVec3, flat: DQuat, up: DVec3) -> (DVec3, DQuat, f64) {
        let level = |v: DVec3| v.reject_from(up);
        let high = (spot.dot(up) + self.reach + CLEAR).max(self.from.dot(up));
        let lifted = level(self.from).clamp_length_max(CLOSE) + up * high;
        let over = level(spot) + up * (spot.dot(up) + DOWN_FROM);
        let legs = [self.from, lifted, over, spot];
        let turns = [self.hung, self.hung, flat, flat];
        let mut left = self.time;
        for (k, pace) in [PACE, PACE, SETS].into_iter().enumerate() {
            let long = (legs[k + 1] - legs[k]).length().max(1e-6) / pace;
            if left < long {
                let t = left / long;
                let ends = left - long;
                let turn = turns[k].slerp(turns[k + 1], t).normalize();
                return (legs[k].lerp(legs[k + 1], t), turn, ends.min(-1e-6));
            }
            left -= long;
        }
        (spot, flat, left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_lifted_clear_before_it_goes_over_and_comes_down_flat() {
        let up = DVec3::Y;
        let hung = DQuat::from_rotation_z(1.2);
        let (from, spot) = (DVec3::new(0.3, -0.3, 0.2), DVec3::new(0.1, -0.15, 0.8));
        let mut laying = Laying {
            from,
            hung,
            reach: 0.3,
            time: 0.0,
        };
        let mut was = from;
        let mut there = -1.0;
        while there < 0.0 && laying.time < 5.0 {
            let (at, turn, t) = laying.now(spot, DQuat::IDENTITY, up);
            // At a hand's pace all the way, and never low, still turned, over there.
            assert!((at - was).length() < PACE * 0.011);
            let near = (at - spot).reject_from(up).length() < 0.3;
            let tipped = turn.angle_between(DQuat::IDENTITY);
            assert!(!near || at.y - spot.y > 0.3 * creeer_math::det::sin(tipped) - 1e-9);
            (was, there) = (at, t);
            laying.time += 0.01;
        }
        assert!((was - spot).length() < 0.02 && laying.time < 1.8);
    }
}
