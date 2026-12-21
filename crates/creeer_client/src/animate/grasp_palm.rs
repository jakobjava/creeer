//! A small thing in one hand (a stone, a lump of charcoal): in the palm, from the hand's own
//! side. Where the hand goes follows the body, and only how far the thing reaches that way
//! follows its turn, so nothing jumps as the player looks about. (2026-12-21, the user: "the
//! arms move in weird ways": the hand was put on whichever side of the box about the stone
//! faced right, and whipped round it at 4 m/s each time that became another side.)

use super::super::hands::{HandShape, Hold};
use super::{Load, Reach, Reaching, WRAP_MOST, frame};
use creeer_math::glam::DVec3;

/// The most a thing held in the palm reaches from its middle (m): 14 cm across, about what a
/// man's hand closes round. Bigger, it is held under its edge.
const PALM_MOST: f64 = 0.07;

impl Load {
    /// Whether the hand closes round it, whichever way it is turned.
    pub(super) fn fits_a_palm(&self) -> bool {
        self.half.max_element() <= PALM_MOST
    }

    /// How far its surface reaches from the point held along `way` (the world's frame, m): its
    /// support, which changes smoothly however it is turned.
    fn reaches_out(&self, way: DVec3) -> f64 {
        let way = self.frame.rotation.inverse() * way;
        let from_grip = (self.centre - self.grip).dot(way);
        if let Some(r) = self.ball {
            return from_grip + r;
        }
        if self.points.is_empty() {
            return from_grip + self.half.dot(way.abs());
        }
        (self.points.iter())
            .map(|p| (*p - self.grip).dot(way))
            .fold(0.0, f64::max)
    }

    /// In the right hand's palm: the palm on its side to the body's right, the thumb up, the
    /// fingers round its far side the way the arm reaches.
    pub(super) fn in_palm(&self, body: &Reaching, hand: &HandShape) -> Reach {
        let held = self.held();
        let right = body.forward.cross(body.up).normalize_or(DVec3::X);
        // The fingers the way the arm reaches, level across the thumb's.
        let reach = (held - body.from[0]).reject_from(body.up) + body.forward * 0.3;
        let z = reach.reject_from(right).normalize_or(body.forward);
        // Reaching down, the fingers point down with the arm.
        let down = (body.from[0] - held).dot(body.up).max(0.0);
        let z = (z - body.up * (down / (down + 0.5))).normalize_or(z);
        // The palm faces left, into the thing.
        let x = -right * hand.palm_sign();
        let y = z.cross(x).normalize_or(body.up);
        let out = self.reaches_out(right).max(0.0);
        let wrap = (out.min(WRAP_MOST) * 1e3).round() * 1e-3;
        Reach {
            hold: Hold::Grip(wrap),
            frame: frame(held + right * (out - wrap), x, y, z),
        }
    }
}
