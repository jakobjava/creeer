//! How the hands bring a thing with a hole on a shaft, and off it (ADR-0166): before its free end,
//! the hole in line with it, and along it as far as it is aimed; off it, back along it first.

use super::vice::Brings;
use creeer_math::glam::{DQuat, DVec3};
use creeer_server::client::{Connection, InVice, OnShaft, Rests};

/// Its middle no farther off the shaft's than this (m), and so nearly along it (rad), it goes on;
/// and on it, that far off twice over.
const IN_LINE: f64 = 0.004;
const SQUARE: f64 = 0.03;
/// Beside the shaft, not past its end yet by all but so much (m), it is brought out before it first.
const PAST: f64 = 0.01;
/// So much farther out it is turned over (its part of how far it reaches).
const OVER: f64 = 0.4;
/// Farther than this off its way there (rad) it is turned about more than the shaft.
const TILTED: f64 = 0.15;
/// How fast the hands bring it before the shaft, and along it (m/s).
const TO_IT: f64 = 1.2;
const ALONG: f64 = 0.7;

/// What takes a thing in where it is aimed, by a way of its own.
#[derive(Clone, Copy, Debug)]
pub(super) enum Home {
    Vice(InVice),
    Shaft(OnShaft),
}

impl Home {
    pub(super) fn at(
        c: &Connection,
        aim: (DVec3, DVec3),
        turn: DQuat,
        sides: &Rests,
    ) -> Option<Self> {
        (c.in_vice(aim, turn).map(Self::Vice))
            .or_else(|| c.on_shaft(aim, turn, sides).map(Self::Shaft))
    }

    /// Where the crosshair is on it.
    pub(super) fn on(&self) -> DVec3 {
        match self {
            Self::Vice(v) => v.on,
            Self::Shaft(s) => s.on,
        }
    }

    /// The way out of it.
    pub(super) fn out(&self) -> DVec3 {
        match self {
            Self::Vice(v) => v.out,
            Self::Shaft(s) => s.out,
        }
    }

    pub(super) fn turn(&self) -> DQuat {
        match self {
            Self::Vice(v) => v.turn,
            Self::Shaft(s) => s.turn,
        }
    }

    pub(super) fn vice(&self) -> Option<InVice> {
        match self {
            Self::Vice(v) => Some(*v),
            Self::Shaft(_) => None,
        }
    }

    pub(super) fn shaft(&self) -> Option<OnShaft> {
        match self {
            Self::Vice(_) => None,
            Self::Shaft(s) => Some(*s),
        }
    }
}

/// A body stands no nearer to the way a thing comes on a shaft than this (m), and steps back so
/// fast (its part of a step up) from as much nearer.
const ROOM: f64 = 0.44;
const BACK: f64 = 0.6;
const CROWDS: f64 = 0.06;

/// How a player at `me` steps to leave room for what goes on `s` before them: back, or not on. None:
/// they may step up to it. (They stepped up to the place on the shaft, its free end at their belly
/// and the cog in the air beside them; 2026-12-31.)
fn makes_room(s: &OnShaft, me: DVec3, up: DVec3) -> Option<DVec3> {
    let on = (me - s.spot).dot(s.out).clamp(0.0, s.far);
    let off = (me - s.spot - s.out * on).reject_from(up);
    let near = off.length();
    let back = off.normalize_or(s.out) * BACK;
    (near < ROOM).then_some(if near < ROOM - CROWDS {
        back
    } else {
        DVec3::ZERO
    })
}

/// The way a thing `off` its place on `s` and `turned` so goes next, from that place, how fast (m/s),
/// and whether it is turned meanwhile; and whether it is on the shaft.
pub(crate) fn next(s: &OnShaft, off: DVec3, turned: DQuat) -> (bool, DVec3, f64, bool) {
    let before = off.dot(s.out);
    let beside = off.reject_from(s.out).length();
    let own = s.turn.inverse() * s.out;
    let tilt = (turned * own).angle_between(s.out);
    let is_on = before < s.far - PAST;
    let on = if is_on { 2.0 } else { 1.0 };
    if beside < on * IN_LINE && tilt < on * SQUARE {
        // (One that does not fit is held before it.)
        let to = if s.fits { 0.0 } else { s.far };
        return (is_on, s.out * to, ALONG, true);
    }
    if tilt > TILTED {
        // Out before it, clear of its end however it is turned over there.
        let clear = s.far * (1.0 + OVER) + s.reach;
        let there = before > clear - PAST;
        let aside = if is_on {
            off.reject_from(s.out)
        } else {
            DVec3::ZERO
        };
        return (is_on, aside + s.out * clear, TO_IT, there || !is_on);
    }
    if is_on && beside > on * IN_LINE {
        return (true, off + s.out * (s.far - before), TO_IT, false);
    }
    (is_on, s.out * s.far, TO_IT, true)
}

/// The shaft it goes on, or comes off; and where it is held on its way.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct AtShaft {
    shaft: Option<OnShaft>,
    held: Option<(DVec3, DQuat)>,
    /// The player steps back from it, or goes no nearer.
    pub(super) makes_room: bool,
}

impl AtShaft {
    /// How a player at `me` steps for it to go on `s`, if not as for anything they put down.
    pub(super) fn steps(&mut self, s: Option<OnShaft>, me: DVec3) -> Option<DVec3> {
        let back = s.and_then(|s| makes_room(&s, me, me.normalize()));
        // (Room enough: they stand, till they step up to it again.)
        let ends = std::mem::replace(&mut self.makes_room, back.is_some());
        back.or(ends.then_some(DVec3::ZERO))
    }

    /// Where it is held `dt` seconds on, off the body at `body` (m), and how turned, going `into` a
    /// place on a shaft from `at`, turned `turned`; nothing if no shaft has to do with it.
    pub(super) fn goes(
        &mut self,
        into: Option<OnShaft>,
        (at, turned): (DVec3, DQuat),
        body: DVec3,
        dt: f64,
    ) -> Option<(DVec3, DQuat)> {
        let Some(s) = into.or(self.shaft) else {
            self.held = None;
            return None;
        };
        let (is_on, mut to, fast, turns) = next(&s, at - s.spot, turned);
        if into.is_none() {
            // Aimed elsewhere: off it first, then as anything goes.
            if !is_on {
                *self = Self::default();
                return None;
            }
            to = s.out * s.far;
        }
        self.shaft = Some(s);
        let held = self.held.unwrap_or((at - body, turned));
        let goes = Brings {
            to: s.spot + to - body,
            fast,
            turn: turns.then_some(s.turn),
        };
        self.held = Some(goes.step(held, at - body, dt));
        self.held
    }
}
