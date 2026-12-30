//! The way a hand lays a tool down (ADR-0129, ADR-0139): up from where it hangs, over, and down on
//! its flat side in one movement. (Pulled straight there, a saw caught under the bench's edge from
//! the hip, or came at 4 m/s, struck and was thrown to the ground; 2026-12-23. In three straight
//! pieces at one speed it went as a crane does; 2026-12-24.) Each part of the way, lifting, going
//! over, turning and setting down, has the speed of a person's reach: none at its ends and the most
//! half-way, the least jerk (Flash and Hogan 1985); and the next begins before the last is done.
//! It is the hand that goes so, the tool turning about it: led by its middle, a saw's handle swung
//! out in an arc a hand's breadth beyond the reach, and the arm and trunk after it.

use creeer_math::glam::{DQuat, DVec3};

/// The fastest the hand goes on any part of the way (m/s), and how high over its place a tool
/// comes there (m, beyond its own reach as it hangs).
const PACE: f64 = 1.6;
const CLEAR: f64 = 0.04;
/// And the fastest it is turned (rad/s).
const ROUND: f64 = 8.0;
/// The least it takes (s).
const LEAST: f64 = 0.7;
/// When each part begins and ends, of the whole time: turned flat before it is low over its
/// place, and lifted before it is over the edge of a bench.
const LIFTS: (f64, f64) = (0.0, 0.45);
const GOES: (f64, f64) = (0.15, 0.8);
const TURNS: (f64, f64) = (0.1, 0.7);
const SETS: (f64, f64) = (0.55, 1.0);
/// The most a least-jerk movement's speed is, of its mean.
const PEAK: f64 = 1.875;

/// How far along a least-jerk movement from `ends.0` to `ends.1` is at `t`.
fn along(t: f64, ends: (f64, f64)) -> f64 {
    let x = ((t - ends.0) / (ends.1 - ends.0)).clamp(0.0, 1.0);
    x * x * x * (10.0 + x * (6.0 * x - 15.0))
}

/// A tool being laid down: where its middle was, off the body's (m), how it was turned, where the
/// hand has it (its frame, m), how far it reaches from its middle as it hangs (m), and for how
/// long it has been on its way (s).
#[derive(Clone, Copy, Debug)]
pub struct Laying {
    pub from: DVec3,
    pub hung: DQuat,
    pub grip: DVec3,
    pub reach: f64,
    pub time: f64,
}

impl Laying {
    /// How far along it is (0 to 1): the body goes over and the hand turns with it all the way.
    pub fn over(&self, spot: DVec3, flat: DQuat, up: DVec3) -> f64 {
        along(self.time / self.whole(spot, flat, up).0, (0.0, SETS.1))
    }

    /// How long it takes from beginning to end (s).
    pub fn lasts(&self, spot: DVec3, flat: DQuat, up: DVec3) -> f64 {
        self.whole(spot, flat, up).0
    }

    /// When (s) it comes to be only `above` over its place (m), on its way down.
    pub fn hovers(&self, (spot, flat): (DVec3, DQuat), up: DVec3, above: f64) -> f64 {
        let (whole, high, _) = self.whole(spot, flat, up);
        let part = 1.0 - above / (high - spot.dot(up)).max(above);
        let (mut lo, mut hi) = SETS;
        for _ in 0..16 {
            let mid = 0.5 * (lo + hi);
            if along(mid, SETS) < part {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo * whole
    }

    /// How long it takes (s), how high its middle goes, and from where to where the hand goes on
    /// the level (m).
    fn whole(&self, spot: DVec3, flat: DQuat, up: DVec3) -> (f64, f64, [DVec3; 2]) {
        let level = |v: DVec3| v.reject_from(up);
        let (low, down) = (self.from.dot(up), spot.dot(up));
        let high = (down + self.reach + CLEAR).max(low);
        // (Level, the hand's way; up and down, its middle's, to be clear of what is there.)
        let from = level(self.from + self.hung * self.grip);
        let to = level(spot + flat * self.grip);
        // As long as its fastest part takes at a hand's pace.
        let whole = [
            (high - low, LIFTS),
            ((to - from).length(), GOES),
            (high - down, SETS),
        ]
        .map(|(far, (a, b))| PEAK * far / (PACE * (b - a)))
        .into_iter()
        .chain([PEAK * self.hung.angle_between(flat) / (ROUND * (TURNS.1 - TURNS.0))])
        .fold(LEAST, f64::max);
        (whole, high, [from, to])
    }

    /// Where its middle is by now on its way to `spot` (off the body's middle) and how it is
    /// turned, to lie turned `flat`; and how long it has been there (s, negative before).
    pub fn now(&self, spot: DVec3, flat: DQuat, up: DVec3) -> (DVec3, DQuat, f64) {
        let level = |v: DVec3| v.reject_from(up);
        let (low, down) = (self.from.dot(up), spot.dot(up));
        let (whole, high, [from, to]) = self.whole(spot, flat, up);
        let t = self.time / whole;
        let height = low + (high - low) * along(t, LIFTS) - (high - down) * along(t, SETS);
        let turn = self.hung.slerp(flat, along(t, TURNS)).normalize();
        let hand = from.lerp(to, along(t, GOES));
        let at = hand - level(turn * self.grip) + up * height;
        (at, turn, self.time - whole)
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
            grip: DVec3::ZERO,
            reach: 0.3,
            time: 0.0,
        };
        let mut was = from;
        let mut there = -1.0;
        while there < 0.0 && laying.time < 5.0 {
            let (at, turn, t) = laying.now(spot, DQuat::IDENTITY, up);
            // At a hand's pace all the way, and never low, still turned, over there.
            assert!((at - was).length() < 1.5 * PACE * 0.01);
            let near = (at - spot).reject_from(up).length() < 0.3;
            let tipped = turn.angle_between(DQuat::IDENTITY);
            assert!(!near || at.y - spot.y > 0.3 * creeer_math::det::sin(tipped) - 1e-9);
            (was, there) = (at, t);
            laying.time += 0.01;
        }
        assert!((was - spot).length() < 0.02 && laying.time < 1.8);
        // Held on its way while it is aimed: just over its place, wherever that is.
        for spot in [spot, spot + DVec3::new(-0.3, 0.2, -0.1)] {
            laying.time = laying.hovers((spot, DQuat::IDENTITY), up, 0.03);
            let (at, turn, _) = laying.now(spot, DQuat::IDENTITY, up);
            let off = at - spot;
            assert!((off.y - 0.03).abs() < 0.002, "{off}");
            assert!(off.reject_from(up).length() < 0.01, "{off}");
            assert!(turn.angle_between(DQuat::IDENTITY) < 0.05, "{turn}");
        }
    }
}
