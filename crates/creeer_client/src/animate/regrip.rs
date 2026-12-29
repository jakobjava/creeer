//! A hand that takes what it lays down by another place (ADR-0144): the thing at rest, the hand
//! opens, goes over to there and closes; and how far the body goes down for what it works at.

use super::hands::Hold;
use super::resting::led;
use super::working::{Work, Working};
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// How high the hand goes on its way from one place to the other (m), and how much wider than the
/// new one its fingers open (m).
const LIFTED: f64 = 0.07;
const OPENS: f64 = 0.018;
/// The body goes down so far ahead of the hand that comes to it (of its time): the hips follow a
/// little late, and an arm at its full length had its handle only when they were down.
const AHEAD: f64 = 0.15;

/// How a handle's own frame lies in the hand's (`work_view::gripped`).
fn handle() -> DQuat {
    DQuat::from_mat3(&DMat3::from_cols(DVec3::Z, DVec3::X, DVec3::Y))
}

impl Work {
    /// Where the thing's own handle is, and how that lies, as a hand's grip there is: with the hand
    /// at `on`, where it has the thing.
    pub(super) fn own_handle(&self, on: Frame64) -> Frame64 {
        let Some((at, way)) = self.taken else {
            return on;
        };
        let turn = on.rotation * handle().inverse() * way.inverse();
        Frame64::new(on.position - turn * at, (turn * handle()).normalize())
    }

    /// The hand on its way to there from where it had it, if it is (`shifts`).
    pub(super) fn shifted(&self, up: DVec3) -> Frame64 {
        let Some((from, t)) = self.shifts else {
            return self.grip;
        };
        let (s, roll) = (led(t), DQuat::from_rotation_y(self.round));
        let to = self.grip.rotation * roll;
        let to = if from.rotation.dot(to) < 0.0 { -to } else { to };
        Frame64::new(
            from.position.lerp(self.grip.position, s) + up * (LIFTED * 4.0 * s * (1.0 - s)),
            (from.rotation.slerp(to, s) * roll.inverse()).normalize(),
        )
    }

    /// How the right hand holds what it has another way than it carries it, if it does.
    pub(super) fn holds_anew(&self) -> Option<Hold> {
        let open = self.shifts.map_or(0.0, |(_, t)| {
            let near = (t.min(1.0 - t) / 0.3).clamp(0.0, 1.0);
            OPENS * near * near * (3.0 - 2.0 * near)
        });
        let radius = self.radius + open;
        match self.pinched {
            Some(_) => Some(self.hold()),
            None if self.taken.is_none() && self.shifts.is_none() => None,
            None if self.slant => Some(Hold::Slant(radius)),
            None => Some(Hold::Grip(radius)),
        }
    }
}

impl Working {
    /// How far the body is to go down now for what the hands work at (m).
    pub(super) fn sinks(&self) -> f64 {
        self.at.filter(|_| self.on).map_or(0.0, |w| {
            let gone = match (w.comes, w.bound) {
                (Some(t), _) => led((t + AHEAD).min(1.0)),
                (None, Some((_, gone))) => gone,
                (None, None) => 0.0,
            };
            w.down * gone
        })
    }
}
