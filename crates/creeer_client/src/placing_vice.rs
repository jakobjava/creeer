//! How the hands bring a thing between the jaws of a vice, and out of it (ADR-0149): up before
//! them, turned upright there, over the mouth, and down into it; out of it, up first. At the pace
//! of hands: sent straight there it was over the jaws and turned a quarter round within a sixth of a
//! second, struck the hook off the bench's edge and the jaw off the bench (2026-12-26).

use creeer_math::glam::{DQuat, DVec3};
use creeer_server::client::{InVice, Rests};

/// Its lowest comes so far over the jaws before it goes in (m), its middle so far before them for
/// as long as it is [`TILTED`] from upright or more (rad).
const OVER_JAWS: f64 = 0.04;
const BEFORE_JAWS: f64 = 0.12;
const TILTED: f64 = 0.5;
/// So nearly over its place across the mouth and along it (m), and so nearly upright (rad), it
/// goes in; and on in, that far off twice over.
const IN_LINE: f64 = 0.006;
const BESIDE_IT: f64 = 0.03;
const SQUARE: f64 = 0.05;
/// Lower than the jaws' top by this (m) it is in.
const IN: f64 = 0.01;
/// So much lower than over the jaws (m) it is brought up first, and turned no farther meanwhile;
/// what hangs lower than their top, drawn back so far clear of them before (m). (Straight up from
/// the hip it was caught under the jaw; 2026-12-26.)
const LOW: f64 = 0.05;
const CLEAR: f64 = 0.05;
/// How fast the hands bring it, and in and out (m/s) and turn it (rad/s), slowing to it (1/s).
const BRINGS: f64 = 1.2;
const SINKS: f64 = 0.6;
const TURNS: f64 = 4.0;
const SLOWS: f64 = 12.0;
/// It is held no farther than this (m) from where it is: what stops it is not pressed.
const AHEAD: f64 = 0.08;

/// The vice it goes into, or comes out of; and where it is held on its way, off the body (m), and
/// how turned.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct AtVice {
    jaws: Option<InVice>,
    held: Option<(DVec3, DQuat)>,
}

/// `off` its place in `v` and `turned` so: whether a thing of these `sides` is in between the jaws,
/// and the way it goes next, from its place there, how fast (m/s) and whether it is turned meanwhile.
fn next(
    v: &InVice,
    sides: &Rests,
    (off, turned): (DVec3, DQuat),
    up: DVec3,
) -> (bool, DVec3, f64, bool) {
    let through = v.turn.inverse() * v.out;
    let tilt = (turned * through).angle_between(v.out);
    let (before, high) = (off.dot(v.out).abs(), off.dot(up));
    let along = off.reject_from(up).reject_from(v.out).length();
    // (In them it stays, whichever way round it is turned there.)
    if high < v.deep - IN && before < BESIDE_IT && tilt < TILTED {
        return (true, DVec3::ZERO, SINKS, true);
    }
    let top = v.deep + OVER_JAWS;
    let on = if high < top - 0.5 * OVER_JAWS {
        2.0
    } else {
        1.0
    };
    if before < on * IN_LINE && along < on * BESIDE_IT && tilt < on * SQUARE {
        return (false, DVec3::ZERO, SINKS, true);
    }
    if high < top - LOW {
        let (hangs, was) = (sides.hangs(turned, up), sides.hangs(v.turn, up));
        let clear = v.front + sides.hangs(turned, v.out) + CLEAR;
        let ahead = off.dot(v.out);
        if high - hangs < v.deep - was && ahead > 0.0 && ahead < clear - 0.5 * CLEAR {
            return (false, off + v.out * (clear - ahead), BRINGS, false);
        }
        return (false, off.reject_from(up) + up * top, BRINGS, false);
    }
    let before = v.out * (BEFORE_JAWS * (tilt / TILTED).min(1.0));
    (false, up * top + before, BRINGS, true)
}

impl AtVice {
    /// Where it is held `dt` seconds on, off the body at `body` (m), and how turned, going `into` a
    /// vice from `at`, turned `turned`; nothing if no vice has to do with it.
    pub(super) fn goes(
        &mut self,
        into: Option<InVice>,
        sides: &Rests,
        (at, turned): (DVec3, DQuat),
        (body, up): (DVec3, DVec3),
        dt: f64,
    ) -> Option<(DVec3, DQuat)> {
        let Some(v) = into.or(self.jaws) else {
            self.held = None;
            return None;
        };
        let (is_in, mut to, fast, turns) = next(&v, sides, (at - v.spot, turned), up);
        if into.is_none() {
            // Aimed elsewhere: up out of it first, then as anything goes.
            if !is_in {
                *self = Self::default();
                return None;
            }
            to = up * (v.deep + OVER_JAWS);
        }
        self.jaws = Some(v);
        let held = self.held.unwrap_or((at - body, turned));
        let goes = Brings {
            to: v.spot + to - body,
            fast,
            turn: turns.then_some(v.turn),
        };
        self.held = Some(goes.step(held, at - body, dt));
        self.held
    }
}

/// Where the hands bring it next, off the body (m), how fast (m/s), and how it is to be turned (none:
/// as it is).
pub(super) struct Brings {
    pub to: DVec3,
    pub fast: f64,
    pub turn: Option<DQuat>,
}

impl Brings {
    /// Where it is `held`, and how turned, `dt` seconds on, itself being at `at` (off the body, m).
    pub(super) fn step(self, held: (DVec3, DQuat), at: DVec3, dt: f64) -> (DVec3, DQuat) {
        let (held, turn) = held;
        let eased = 1.0 - creeer_math::det::exp(-SLOWS * dt);
        let goes = self.to - held;
        let held = held + goes * eased.min(self.fast * dt / goes.length().max(1e-9));
        let held = at + (held - at).clamp_length_max(AHEAD);
        let turn = self.turn.map_or(turn, |to| {
            let far = turn.angle_between(to);
            turn.slerp(to, eased.min(TURNS * dt / far.max(1e-9)))
                .normalize()
        });
        (held, turn)
    }
}

#[cfg(test)]
#[path = "placing_vice_tests.rs"]
mod tests;
