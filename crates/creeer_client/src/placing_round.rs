//! Which way round a thing is put down (ADR-0139, ADR-0143): as the arm has it easiest, until the
//! player turns the wheel with G held. It is turned in the hand over its place, a notch at a time;
//! where no wrist goes on, it stops, or if it is short the hand swings it over to the next way round
//! that an arm has it. How it follows the crosshair meanwhile is in `placing_follow.rs`.

#[path = "placing_follow.rs"]
mod follow;

use super::{Holding, Placing};
use creeer_math::glam::{DQuat, DVec3};
use creeer_render::Camera;
use creeer_server::Connection;
use creeer_server::client::Laying;
use follow::drawn_in;
use std::f64::consts::TAU;
use std::time::{Duration, Instant};

/// A notch of the wheel (rad: 15 degrees; a fifth of it with Ctrl), and round in so many.
const NOTCH: f64 = TAU / 24.0;
const NOTCHES: i32 = 24;
/// For so long it is told that it goes no farther (s).
const TELLS: Duration = Duration::from_secs(2);
/// It turns there, its handle rolling in the fingers, so fast at most (rad/s) and slowing to it (1/s).
const TURNS: f64 = 3.5;
const SLOWS: f64 = 12.0;
/// Farther round than this (rad) it is swung over, if it is so far on its way (0 to 1).
const SWINGS: f64 = 0.7;
const NEARLY: f64 = 0.75;
/// What reaches no farther than this (m). (A saw swung past the eyes.)
const SHORT_ENOUGH: f64 = 0.2;
/// While it is aimed it is held so far over its place (m), slowing down to there over so long (s);
/// what no hand lays down in one movement, once G has been held so long (s).
const OVER: f64 = 0.03;
const STOPS: f64 = 0.12;
const HELD: Duration = Duration::from_millis(250);

/// A hand this near a tool's handle (m) has it; and how often its place is brought nearer for it.
const SHORT: f64 = 0.02;
const NEARER: u32 = 3;

/// How it is being turned.
#[derive(Clone, Copy, Debug)]
pub(super) struct Round {
    /// The notches the wheel has turned, not yet followed; and whether it is turned so at all.
    notches: f64,
    meant: bool,
    /// How it is turned over its place by now, on its way to [`Placing::turn`], and how far its
    /// handle has rolled in the hand (rad).
    pub turn: DQuat,
    pub rolled: f64,
    /// How far the trunk turns with it there, and is to (rad).
    pub twist: f64,
    twists: f64,
    /// When no arm turned it farther.
    stuck: Option<Instant>,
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
            meant: false,
            turn,
            rolled: 0.0,
            twist: 0.0,
            twists: 0.0,
            stuck: None,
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
        let pace = match &self.laying {
            Some(l) if self.aiming => {
                let over = l.hovers((self.spot - body, r.turn), up, OVER);
                ((over - l.time) / STOPS).clamp(0.0, 1.0)
            }
            _ => 1.0,
        };
        r.pace = if self.aiming {
            pace
        } else {
            (r.pace + dt / STOPS).min(1.0)
        };
        let hangs = self.aiming && self.laying.is_none() && self.since.elapsed() > HELD;
        let to = if hangs { OVER } else { 0.0 };
        r.over += (to - r.over) * (1.0 - creeer_math::det::exp(-SLOWS * dt));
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
        let p = self.placing.as_ref()?;
        let ((eye, way), up) = (p.aim, p.spot.normalize());
        let held = p.aiming && p.since.elapsed() > HELD;
        let far = (p.spot - eye).dot(up) / way.dot(up);
        (held && way.dot(up) < -0.05 && far > 0.0).then(|| eye + way * far)
    }

    /// If something is being put down: whether it is still aimed, and whether it was just to be
    /// turned farther round than an arm has it.
    pub(crate) fn turning_down(&self) -> Option<(bool, bool)> {
        let p = self.placing.as_ref()?;
        let stuck = p.round.stuck.is_some_and(|t| t.elapsed() < TELLS);
        Some((p.aiming, p.aiming && stuck))
    }

    /// The wheel turned `notches` as something is put down: it is to lie turned so much farther.
    pub(crate) fn turns_round(&mut self, notches: f64) {
        let Some(p) = self.placing.as_mut().filter(|p| p.aiming) else {
            return;
        };
        if p.tool {
            p.round.notches += notches;
        } else {
            self.pending_yaw -= notches * NOTCH;
        }
    }

    /// Turns a tool just begun to be put down the way the arm lays it easiest, once, and then as
    /// the player turns it; and has the hand come to one just begun to be taken up as it does
    /// easiest.
    pub(crate) fn lay_easily(
        &mut self,
        camera: &Camera,
        c: &Connection,
        animator: &crate::animate::Animator,
    ) {
        self.take_easily(camera, c, animator);
        self.keeps_near(c, animator);
        let begun = (self.placing.as_ref())
            .is_some_and(|p| p.tool && !p.done && (p.rolled.is_none() || p.round.notches != 0.0));
        let (Some(id), true) = (self.load, begun) else {
            return;
        };
        let (Some(look), Some((_, up)), Some(body)) =
            (c.items.get(&id), c.hold_origin(), c.avatar())
        else {
            return;
        };
        let Some(grip) = look.grip else {
            return;
        };
        let radius = crate::people_held::haft(&look.parts, grip);
        let Some(p) = &mut self.placing else {
            return;
        };
        let forward = p.aim.1.reject_from(up).normalize_or(DVec3::X);
        let ((eye, way), sides, was) = (p.aim, p.sides.clone(), p.round.rolled);
        let body = (body.position, up, forward);
        let work = |spot: DVec3, turn| crate::work_view::gripped(spot + turn * grip, turn, radius);
        let rests = |way: DVec3, turn| c.resting_spot(eye, way, (turn, false), &sides);
        // (From where it is aimed: `spot` may be the nearer place found for it a moment ago, and
        // told from there it was laid at the far one again, out of the hand.)
        let spot = rests(way, p.turn).map_or(p.spot, |(aimed, _)| aimed);
        // How it lies turned one of `flats`, or just `so`; as far off as the hand gets with it, if
        // it was aimed farther (on its own it glided the rest of the way; 2026-12-24).
        let lies = |flats: &[DQuat], so: bool| {
            let lays = |spot: DVec3, flats: &[DQuat]| {
                if so {
                    let turn = *flats.first()?;
                    return animator.lays_so(body, (turn, &work(spot, turn)), was);
                }
                animator.lays(body, flats, &|turn| work(spot, turn))
            };
            let mut lain = lays(spot, flats)?;
            let mut place = rests(way, lain.turn)?;
            let mut nearer = 0.0;
            for _ in 0..NEARER {
                if lain.short < SHORT {
                    break;
                }
                nearer += lain.short + SHORT;
                let to = drawn_in((eye, way), place.0, (body.0, up), nearer);
                let Some(to) = rests(to, lain.turn) else {
                    break;
                };
                (place, lain) = (to, lays(to.0, &[to.1])?);
            }
            Some((lain, place, nearer))
        };
        let turned = |by: f64| DQuat::from_axis_angle(up, by) * p.turn;
        let able = |by: f64| {
            let to = lies(&[turned(by).normalize()], true)?;
            (to.0.able && to.0.short < SHORT).then_some(to)
        };
        let found = if p.round.notches != 0.0 {
            // On round from there, past what no arm does; never back round to where it was.
            let by = p.round.notches * NOTCH;
            let swings = p.laying.is_some_and(|l| l.reach < SHORT_ENOUGH);
            (0..if swings { NOTCHES / 2 } else { 1 })
                .find_map(|k| able(by + f64::from(k) * NOTCH * by.signum()))
        } else if p.round.meant {
            // As the player has it, or as near to that as an arm does.
            (0..NOTCHES)
                .map(|k| f64::from((k + 1) / 2) * if k % 2 == 0 { NOTCH } else { -NOTCH })
                .find_map(able)
                .or_else(|| lies(&[p.turn], true))
        } else {
            lies(&sides.lying(p.turn, up), false)
        };
        // (As it sets out it is not turned so yet at all.)
        let gone = (p.laying.as_ref()).map_or(0.0, |l| l.over(p.spot - body.0, p.turn, up));
        let first = p.rolled.is_none() && !p.round.meant && gone < 1.0 - NEARLY;
        p.round.meant |= p.round.notches != 0.0;
        p.round.notches = 0.0;
        if let Some((lain, place, nearer)) = found {
            p.round.nearer = nearer;
            self.orientation = lain.turn;
            if first {
                (p.round.turn, p.round.rolled) = (place.1, lain.roll);
            }
            p.round.twists = lain.twist;
            p.round.stuck = None;
            p.lies(place, lain.roll, (body.0, up));
        } else if p.rolled.is_none() {
            p.rolled = Some(was);
        } else {
            p.round.stuck = Some(Instant::now());
        }
    }
}
