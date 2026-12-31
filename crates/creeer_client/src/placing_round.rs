//! Which way round a thing is put down (ADR-0139, ADR-0143): as the arm has it easiest, until the
//! player turns the wheel with G held. It is turned in the hand over its place, a notch at a time;
//! where no wrist goes on, the hand takes it by another place (`placing_grasps.rs`, ADR-0144). How
//! it follows the crosshair meanwhile is in `placing_follow.rs`; how a tool is laid in the first
//! place, in `placing_easily.rs`.

#[path = "placing_easily.rs"]
mod easily;
#[path = "placing_follow.rs"]
mod follow;
#[path = "placing_grasps.rs"]
mod grasps;

use super::{Holding, Placing};
use creeer_math::glam::{DQuat, DVec3};
use creeer_server::client::Laying;
use follow::drawn_in;
pub(super) use follow::{aimed, before_them};
pub(crate) use grasps::Grasp;
use grasps::{Regrip, Seek};
use std::f64::consts::TAU;
use std::time::{Duration, Instant};

/// A notch of the wheel (rad: 15 degrees; a fifth of it with Ctrl).
const NOTCH: f64 = TAU / 24.0;
/// It turns there, its handle rolling in the fingers, so fast at most (rad/s) and slowing to it (1/s).
const TURNS: f64 = 3.5;
const SLOWS: f64 = 12.0;
/// Farther round than this (rad) it is swung over, if it is so far on its way (0 to 1).
const SWINGS: f64 = 0.7;
const NEARLY: f64 = 0.75;
/// So little on its way (0 to 1) it has as good as not set out.
const SETS_OUT: f64 = 0.04;
/// While it is aimed it is held so far over its place (m), slowing down to there over so long (s);
/// what no hand lays down in one movement, once G has been held so long (s).
const OVER: f64 = 0.03;
const STOPS: f64 = 0.12;
const HELD: Duration = Duration::from_millis(250);
/// So little higher than that (m), it is there.
const THERE: f64 = 0.004;
/// The crosshair not moved on for so long, the eyes stay as they are.
const STAYS: Duration = Duration::from_millis(250);

/// A hand this near a tool's handle (m) has it.
const SHORT: f64 = 0.02;

/// How it is being turned.
#[derive(Clone, Copy, Debug)]
pub(super) struct Round {
    /// The notches the wheel has turned, not yet followed.
    notches: f64,
    /// By which of its places the hand has it; whether it is on its way to another, and is being
    /// looked for one.
    pub grasp: usize,
    pub regrip: Option<Regrip>,
    seek: Option<Seek>,
    /// How it is turned over its place by now, on its way to [`Placing::turn`], and how far its
    /// handle has rolled in the hand (rad).
    pub turn: DQuat,
    pub rolled: f64,
    /// How far the trunk turns with it there, and is to (rad).
    pub twist: f64,
    twists: f64,
    /// When the crosshair was last moved on, and the way it looks.
    aimed: Instant,
    looks: DVec3,
    /// Whether it is aimed at a vice that has something in its way there.
    pub taken: bool,
    /// Whether they are to step up after it yet.
    steps: bool,
    /// They walk on their own, or did and have not come to a stand: till they do, or look
    /// elsewhere, its place stays (as they step up to it).
    walks: bool,
    /// Where they were then (the world).
    stood: DVec3,
    /// Along what way from the eyes it is now, on its way to where it is aimed; whether it is on
    /// that way still; how far before what is there it is held (m).
    way: DVec3,
    pub moves: bool,
    back: f64,
    /// How much nearer to the body than it is aimed it goes, for the hand to have it (m).
    nearer: f64,
    /// The last frame's length (s).
    dt: f64,
    /// How fast its way there runs (1: as it does), and how far it is held over its place (m).
    pub pace: f64,
    pub over: f64,
    /// Where it was held last, off the body (m), and how turned.
    pub held: (DVec3, DQuat),
}

impl Round {
    pub(super) fn new(turn: DQuat, way: DVec3) -> Self {
        Self {
            notches: 0.0,
            grasp: 0,
            regrip: None,
            seek: None,
            turn,
            rolled: 0.0,
            twist: 0.0,
            twists: 0.0,
            aimed: Instant::now(),
            looks: way,
            taken: false,
            steps: true,
            walks: false,
            stood: DVec3::ZERO,
            way,
            moves: false,
            back: 0.0,
            nearer: 0.0,
            dt: 0.0,
            pace: 1.0,
            over: 0.0,
            held: (DVec3::ZERO, turn),
        }
    }
}

/// The part of the way there it goes in `dt`, `far` off (rad).
fn part(far: f64, dt: f64) -> f64 {
    let eased = 1.0 - creeer_math::det::exp(-SLOWS * dt);
    eased.min(TURNS * dt / far.max(1e-9))
}

impl Placing {
    /// It turns on for `dt`, and comes to hang over its place while it is aimed.
    pub(super) fn turns(&mut self, dt: f64, body: DVec3, up: DVec3) {
        let r = &mut self.round;
        r.dt = dt;
        let far = r.turn.angle_between(self.turn);
        r.turn = r.turn.slerp(self.turn, part(far, dt)).normalize();
        let left = self.rolled.unwrap_or(r.rolled) - r.rolled;
        r.rolled += left * part(left.abs(), dt);
        r.twist += (r.twists - r.twist) * part((r.twists - r.twist).abs(), dt);
        let mut pace = 1.0;
        if let Some(l) = self.laying.filter(|_| self.aiming) {
            let to = (self.spot - body, r.turn);
            pace = ((l.hovers(to, up, OVER) - l.time) / STOPS).clamp(0.0, 1.0);
            // (Come there it hangs there, however its way there would be from how it is turned now.)
            let high = (l.now(to.0, to.1, up).0 - to.0).dot(up);
            if high < OVER + THERE && l.over(to.0, to.1, up) > NEARLY {
                (self.laying, r.over) = (None, high);
            }
        }
        r.pace = if self.aiming {
            pace
        } else {
            (r.pace + dt / STOPS).min(1.0)
        };
        let hangs = self.aiming && self.laying.is_none() && r.regrip.is_none();
        let hangs = hangs && (self.tool || self.since.elapsed() > HELD);
        let to = if hangs { OVER } else { 0.0 };
        r.over += (to - r.over) * (1.0 - creeer_math::det::exp(-SLOWS * dt));
        self.regrips(dt);
    }

    /// It is to lie turned `turn` at `spot`, its handle rolled `rolled` in the hand: turned there
    /// in the hand, or swung over if that is far round.
    fn lies(&mut self, (spot, turn): (DVec3, DQuat), rolled: f64, (body, up): (DVec3, DVec3)) {
        if self.sets_out(body, up) {
            self.spot = spot;
            self.round.way = drawn_in(self.aim, spot, (body, up), self.round.nearer);
        } else {
            self.round.moves = true;
        }
        (self.turn, self.rolled) = (turn, Some(rolled));
        let Some(laying) = &mut self.laying else {
            return;
        };
        let gone = laying.over(spot - body, self.round.turn, up);
        if self.round.turn.angle_between(turn) < SWINGS {
            return;
        }
        if gone > NEARLY {
            let (from, hung) = self.round.held;
            *laying = Laying {
                from,
                hung,
                time: 0.0,
                ..*laying
            };
        }
        // (On its way still, it goes on to there.)
        if gone > NEARLY || gone < 1.0 - NEARLY {
            self.round.turn = turn;
        }
    }
}

impl Holding {
    /// Where the crosshair has what is put down with G held, for the eyes to stay on.
    pub(crate) fn aims_at(&self) -> Option<DVec3> {
        let Some(p) = self.placing.as_ref() else {
            return self.tips_over().flatten();
        };
        let ((eye, way), up) = (p.aim, p.spot.normalize());
        let held = p.since.elapsed() > HELD || p.steps.way != DVec3::ZERO;
        let held = p.aiming && held;
        // (On its jaws: where what goes in between them ends up is higher or lower with that. On it
        // the eyes went down as it did, the crosshair on with them, and it with that: 12 cm.)
        if let Some(h) = p.home {
            return held.then_some(h.on());
        }
        let far = (p.spot - eye).dot(up) / way.dot(up);
        (held && way.dot(up) < -0.05 && far > 0.0).then(|| eye + way * far)
    }

    /// G let go: it is put down where it was last aimed; or kept in hand, where a
    /// vice is meant and something is in the way of it there.
    pub(crate) fn release_placing(&mut self) {
        self.lets_g_go();
        if self.finds_vice_taken() {
            // (A tool is carried by the hand that has it, not steered.)
            if self.placing.take().is_some_and(|p| p.tool) {
                (self.load, self.initialized) = (None, false);
            }
            return;
        }
        if let Some(p) = &mut self.placing
            && p.aiming
        {
            if p.is_turning() {
                p.lets_go = true; // (Turned as they had it first.)
                return;
            }
            (p.aiming, p.since) = (false, Instant::now());
            // (On its way still, chosen again for where it is let go: it followed the crosshair.)
            if p.laying.is_some() {
                p.rolled = None;
            }
        }
    }

    /// Whether it is held at a vice something else is in, or lies across.
    pub(crate) fn finds_vice_taken(&self) -> bool {
        (self.placing.as_ref()).is_some_and(|p| p.aiming && p.home.is_none() && p.round.taken)
    }

    /// If it is held at a shaft: whether that goes through its hole.
    pub(crate) fn at_shaft(&self) -> Option<bool> {
        let p = self.placing.as_ref().filter(|p| p.aiming)?;
        Some(p.home?.shaft()?.fits)
    }

    /// If something is being put down: whether it is still aimed.
    pub(crate) fn turning_down(&self) -> Option<bool> {
        self.placing.as_ref().map(|p| p.aiming)
    }

    /// Whether it hangs over its place there and the crosshair is not moved on: whatever the body
    /// does to turn it, the eyes stay. (They went with the head at every notch of the wheel; the
    /// user, 2026-12-25: "the camera moves even without any input from me".)
    pub(crate) fn hovers(&self) -> bool {
        self.placing.as_ref().is_some_and(|p| {
            let there = p.laying.is_none() && p.steps.way == DVec3::ZERO;
            p.aiming && there && p.since.elapsed() > HELD && p.round.aimed.elapsed() > STAYS
        })
    }

    /// What of it is to go down between the jaws of a vice: which way is up from there in its own
    /// frame, and how far that way their top is (m).
    pub(crate) fn sinks(&self) -> Option<(DVec3, f64)> {
        let p = self.placing.as_ref()?;
        let (v, up) = (p.home?.vice()?, p.spot.normalize());
        Some((p.turn.inverse() * up, up.dot(v.on - p.spot)))
    }

    /// Whether it is let go of already, and goes on down between the jaws of a vice or on a shaft.
    pub(crate) fn sinks_in(&self) -> bool {
        (self.placing.as_ref()).is_some_and(|p| !p.aiming && p.home.is_some())
    }

    /// Where the player steps up to what they lay down, by themself.
    pub(crate) fn steps_to_lay(&self) -> Option<DVec3> {
        let Some(p) = self.placing.as_ref() else {
            return (self.steps_to_tip()).and(self.tips_over()?);
        };
        (p.steps.way != DVec3::ZERO).then_some(p.spot)
    }

    /// The wheel turned `notches` as something is put down: it is to lie turned so much farther.
    pub(crate) fn turns_round(&mut self, notches: f64) {
        let Some(p) = self.placing.as_mut().filter(|p| p.aiming && !p.lets_go) else {
            return;
        };
        if p.tool {
            p.round.notches += notches;
        } else if let Some(h) = p.home {
            // (On its edge between the jaws or on a shaft, it is turned round there.)
            let turn = DQuat::from_axis_angle(h.out(), notches * NOTCH);
            self.orientation = (turn * self.orientation).normalize();
        } else {
            self.pending_yaw -= notches * NOTCH;
        }
    }

    /// Turned over about the way along the jaws, if it is going between those of a vice, or the level
    /// way across a shaft: its other side to it and its lower end up. Says whether it is.
    pub(crate) fn turns_over(&mut self) -> bool {
        let h = (self.placing.as_ref())
            .filter(|p| p.aiming && !p.lets_go && !p.tool)
            .and_then(|p| p.home);
        if let Some(h) = h {
            let along = h.out().cross(h.on()).normalize_or_zero();
            let over = DQuat::from_axis_angle(along, 0.5 * TAU);
            self.orientation = (over * h.turn()).normalize();
        }
        h.is_some()
    }

    /// Whether it may be: it is aimed at an empty vice or a shaft.
    pub(crate) fn may_turn_over(&self) -> bool {
        (self.placing.as_ref()).is_some_and(|p| p.aiming && p.home.is_some())
    }
}
