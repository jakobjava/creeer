//! A file held in the hand (`work_view.rs`, ADR-0158): it is where the hand has it and at the angle the
//! hand has it, whatever the wood is like. The mouse moves it right, left, up and down as it is seen,
//! the wheel rolls it about its own length; what it meets stops it, and it slides along that. The
//! button held, it is pressed on with the side that met something and drawn to and fro, and takes only
//! what is under that side. (It was laid by the wood, flat on whatever face it was over: a spike could
//! not be filed off straight; the user, 2026-12-29: "the file should be independent of the piece (and
//! the controls should not be relative to the piece)".)

#[path = "work_carving.rs"]
mod carving;
#[path = "work_filing.rs"]
mod filing;
#[path = "work_round.rs"]
mod round;
#[path = "work_sawing.rs"]
mod sawing;
#[path = "work_shaved.rs"]
mod shaved;
use round::Round;
pub(super) use shaved::Taking;

use super::*;
use creeer_math::det;
use creeer_math::glam::DVec2;
use creeer_net::entity::EntityId;
use creeer_sim::solid::bar::{Across, HAIR, Outline, Seen, Stop};

/// How closely it follows the hand (1/s) and how fast at most (m/s); and how fast it is rolled (rad/s).
const FOLLOWS_HAND: f64 = 35.0;
const MOVED: f64 = 1.5;
const ROLLED: f64 = 9.0;
/// What stops it is felt this near round it (m).
const NEAR: f64 = 0.06;
/// It is kept off what it touches by this (m).
const SKIN: f64 = 1.0e-7;
/// Rolled where it is not free, it gives way by no more than this in a frame (m).
const GIVES: f64 = 4.0e-3;
/// Laid at the wood it is held so far off it (m); with no room there it is lifted, no higher than this.
const OFF: f64 = 4.0e-3;
const LIFTED: f64 = 0.30;
/// Which side it is pressed with goes by what the hand last pushed it against: how soon that is
/// forgotten (1/s), and how much more it is pushed against another first (m).
const FORGETS: f64 = 4.0;
const MORE: f64 = 0.6e-3;
/// How fast it is pressed on (m/s); how near the wood is to be as the button is pressed (m); and what
/// it was on gone, it goes no farther than this after it (m). (Its spike off, it would go on into what
/// is below. As far as two strokes take, or it hung over what it had cut.)
const PRESSED: f64 = 0.12;
const COMES: f64 = 0.02;
const FREE: f64 = 2.2e-3;
/// The same of a saw, which cuts nowhere but down: how near the wood is to be, how fast it comes to it,
/// how far it goes on after what it cut, and how far round it its kerf's walls are felt.
const COMES_SAW: f64 = 0.10;
const COMES_AT: f64 = 0.4;
const FREE_SAW: f64 = 8.0e-3;
const FELT_SAW: f64 = 0.20;
/// The hand has no farther to go than this (m).
const YET: f64 = 0.15;
/// Let go of, the hand comes to rest first: so long (s) its way is still the stroke's.
const RESTS: f64 = 0.25;

/// The file, seen along itself: x is to the right of them, y up.
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    /// The blade as it is with its broad side out.
    blade: Blade,
    /// The middle of it where it is over the work, and the ways it is seen by (the world).
    pub at: DVec3,
    along: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    /// How far it is rolled from lying with its broad side down (rad), and which of its sides is
    /// pressed on, so many quarters on from that.
    angle: Angle,
    side: i32,
    /// Where the hand has yet to bring it (m), and how far to roll it (rad).
    goes: DVec2,
    rolls: f64,
    /// What it was lately pushed against (m).
    pushed: DVec2,
    /// What it is pressed on now; and how much farther it goes to meet any (m).
    pub on: Option<EntityId>,
    left: f64,
    /// It is a saw: only its teeth cut, and a kerf holds it. How far it has yet to rise out of one (m).
    saws: bool,
    rises: f64,
    /// What it has sawn off lately.
    off: [Option<EntityId>; 4],
    /// How long the hand is still coming to rest (s).
    rests: f64,
    /// It is a knife, and how that is held.
    knife: Option<carving::Knife>,
}

/// How a file is held: kept as it is from one place to the next.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Angle {
    rolled: f64,
    on_edge: bool,
    /// A knife is tilted for a thicker shaving than at first by so many notches.
    thicker: f64,
}

fn turned(way: DVec2, rad: f64) -> DVec2 {
    let (s, c) = det::sin_cos(rad);
    DVec2::new(c, s).rotate(way)
}

impl Held {
    /// The file brought to where `lie` was aimed at, running `along` level.
    pub(super) fn new(
        c: &Connection,
        blade: Blade,
        (on, into, along): (DVec3, DVec3, DVec3),
        up: DVec3,
        angle: Angle,
    ) -> Option<Self> {
        let along = along.reject_from(up).try_normalize()?;
        let saws = !blade.files();
        let mut f = Self {
            blade: if saws && !blade.edge.pushed {
                Self::sawn_with(blade)
            } else {
                blade
            },
            at: on,
            along,
            right: along.cross(up),
            up,
            angle,
            side: 0,
            goes: DVec2::ZERO,
            rolls: 0.0,
            pushed: DVec2::ZERO,
            on: None,
            left: 0.0,
            saws,
            rises: 0.0,
            off: [None; 4],
            rests: 0.0,
            knife: None,
        };
        if blade.edge.pushed {
            f.saws = false;
            return f.carving(c);
        }
        // (Aimed at from before it, a face has no side here: over it then.)
        let off = -DVec2::new(into.dot(f.right), into.dot(up));
        let off = off.try_normalize().filter(|_| off.length() > 0.3);
        let off = off.unwrap_or(DVec2::Y);
        let ways = [0, 2, 1, 3].map(|k| (k, f.way_of(k).dot(-off)));
        let best = ways
            .into_iter()
            .reduce(|a, b| if b.1 > a.1 + 0.02 { b } else { a });
        f.side = best.filter(|_| !saws).map_or(0, |b| b.0);
        f.at += f.world(off * (f.across().reaches(off) + OFF));
        let lifts = f
            .across()
            .clears(&f.feels(c, 0.0, LIFTED).of, DVec2::Y, LIFTED)?;
        f.at += up * if lifts > 0.0 { lifts + OFF } else { 0.0 };
        Some(f)
    }

    fn world(&self, v: DVec2) -> DVec3 {
        self.right * v.x + self.up * v.y
    }

    /// The way the side so many quarters on from its broad one faces.
    fn way_of(&self, side: i32) -> DVec2 {
        turned(
            DVec2::NEG_Y,
            self.angle.rolled + 0.5 * std::f64::consts::PI * f64::from(side),
        )
    }

    /// The way it is pressed.
    pub(super) fn way_in(&self) -> DVec3 {
        if let Some(k) = &self.knife {
            return self.knife_into(k);
        }
        self.world(self.way_of(self.side))
    }

    /// Whether that is with one of its edges.
    pub(super) fn narrow(&self) -> bool {
        self.side.rem_euclid(2) == 1
    }

    /// Half how wide the side is that is pressed on, and half how thick it is behind that (m).
    fn half(&self) -> (f64, f64) {
        let e = &self.blade.edge;
        let (wide, thick) = (0.5 * e.wide, 0.5 * e.thick);
        if self.narrow() {
            (thick, wide)
        } else {
            (wide, thick)
        }
    }

    /// It as it is felt: a hair narrower than it is, or what its cut leaves be would hold it up.
    fn across(&self) -> Across {
        let e = &self.blade.edge;
        Across {
            at: DVec2::ZERO,
            out: self.way_of(0),
            half: DVec2::new(0.5 * e.wide - HAIR, 0.5 * e.thick - HAIR),
        }
    }

    /// The middle of the side that is pressed on, as it is felt.
    pub(super) fn touches(&self) -> DVec3 {
        if self.knife.is_some() {
            return self.at;
        }
        self.at + self.way_in() * (self.half().1 - HAIR)
    }

    /// The tool's turn and where its grip is, `place` of the blade's length over the work.
    pub(super) fn tool(&self, place: f64) -> (DQuat, DVec3) {
        if let Some(k) = &self.knife {
            return self.knife_tool(k);
        }
        let e = &self.blade.edge;
        let frame = |along: DVec3, out: DVec3| DMat3::from_cols(along, out, along.cross(out));
        let out = self.world(self.way_of(0));
        let turn = frame(self.along, out) * frame(e.along, e.out).transpose();
        let there = e.at - e.out * (0.5 * e.thick) + e.along * place;
        let turn = DQuat::from_mat3(&turn).normalize();
        (turn, self.at - turn * (there - self.blade.grip))
    }

    /// The side it is pressed with is the one it was pushed against something with.
    fn takes_side(&mut self) {
        if self.saws {
            return;
        }
        let most = (0..4).max_by(|a, b| {
            let by = |k: i32| self.pushed.dot(self.way_of(k));
            by(*a).total_cmp(&by(*b))
        });
        let more = |k: &i32| self.pushed.dot(self.way_of(*k) - self.way_of(self.side)) > MORE;
        if let Some(side) = most.filter(more) {
            self.side = side;
        }
    }

    /// The hand moves it, seen so (m).
    pub(super) fn moved(&mut self, by: DVec2) {
        if self.rests <= 0.0 {
            self.goes = (self.goes + by).clamp_length_max(YET);
        }
    }

    /// The hand rolls it by so many notches.
    pub(super) fn notched(&mut self, notches: f64) {
        if self.saws {
            return self.leans_by(notches);
        }
        if self.knife.is_some() {
            return self.angle.thicker_by(notches);
        }
        self.rolls += notches * NOTCH;
    }

    /// A quarter over in the hand, or back: what it is pressed on it is pressed on still, with the
    /// next side.
    fn over(&mut self) {
        let way = if self.angle.on_edge { -1 } else { 1 };
        self.angle.on_edge = !self.angle.on_edge;
        self.rolls += 0.5 * std::f64::consts::PI * f64::from(way);
        self.side -= way;
    }

    /// The button pressed or let go: it comes down on what is near.
    fn press(&mut self, held: bool, near: bool) {
        if self.knife.is_some() {
            return self.press_knife(held);
        }
        (self.goes, self.rises) = (DVec2::ZERO, 0.0);
        self.rests = if held { 0.0 } else { RESTS };
        self.left = if held && near { self.comes() } else { 0.0 };
        self.on = None;
    }

    /// How near the wood is to be as it is pressed on, and how far round it things are felt (m).
    fn comes(&self) -> f64 {
        if self.saws { COMES_SAW } else { COMES }
    }

    fn felt(&self) -> f64 {
        if self.saws { FELT_SAW } else { NEAR }
    }

    /// Whether nothing stands where it is drawn to; pressed on, it is lifted off what is no higher
    /// than `GIVES`.
    fn is_free(&mut self, round: &Round, held: bool) -> bool {
        let (bar, back) = (self.across(), -self.way_of(self.side));
        match bar.clears(&round.of, back, if held { GIVES } else { 0.0 }) {
            Some(up) if up > 0.0 => {
                self.at += self.world(back * (up + SKIN));
                self.left += up + SKIN;
                true
            }
            up => up.is_some(),
        }
    }

    /// A frame of it, the button up.
    fn follows(&mut self, dt: f64, round: &Round) {
        self.rests = (self.rests - dt).max(0.0);
        let mut bar = self.across();
        let turn = self.rolls.clamp(-ROLLED * dt, ROLLED * dt);
        if turn.abs() > 1e-9 {
            self.rolls = if self.rolls_by(&mut bar, &round.of, turn) {
                self.rolls - turn
            } else {
                0.0
            };
        }
        let most = (MOVED * dt).min(0.8 * NEAR);
        let step = (self.goes * (FOLLOWS_HAND * dt).min(1.0)).clamp_length_max(most);
        let step = if self.saws {
            self.out_of_kerf(dt, &bar, &round.of, step)
        } else {
            step
        };
        if self.rises <= 0.0 {
            self.goes -= step;
        }
        self.pushed *= (1.0 - FORGETS * dt).max(0.0);
        self.slides(&mut bar, &round.of, step);
        if self.saws && step.dot(self.way_of(0)) > 0.0 {
            self.finds_kerf(&mut bar, &round.of, sawing::FINDS);
        }
        self.takes_side();
        self.at += self.world(bar.at);
    }

    /// A frame of it, pressed on: as far as the wood lets it.
    fn presses(&mut self, dt: f64, round: &Round) {
        let (mut bar, way) = (self.across(), self.way_of(self.side));
        if self.saws && self.on.is_none() {
            self.finds_kerf(&mut bar, &round.of, sawing::PLAYS);
            self.at += self.world(bar.at);
            bar.at = DVec2::ZERO;
        }
        // (The way to the wood is quick, and slow in it.)
        let fast = if self.saws && self.left > FREE_SAW {
            COMES_AT
        } else {
            PRESSED
        };
        let far = (fast * dt).min(self.left);
        self.on = None;
        let met = bar.meets(&round.of, way * (far + 2.0 * SKIN));
        let gone = met.map_or(far, |s| (s.share * (far + 2.0 * SKIN) - SKIN).max(0.0));
        self.at += self.world(way * gone);
        self.left -= gone;
        if let Some(stop) = met {
            (self.on, self.left) = (
                Some(round.whose[stop.of]),
                if self.saws { FREE_SAW } else { FREE },
            );
        }
    }

    /// Whether there is anything near before the side it is pressed with.
    fn near(&self, round: &Round) -> bool {
        let way = self.way_of(self.side);
        self.across().meets(&round.of, way * self.comes()).is_some()
    }
}

#[cfg(test)]
impl Held {
    /// How far it is rolled (rad), and how deep it is in anything (m).
    pub(super) fn found(&self, c: &Connection, place: f64) -> (f64, f64) {
        let round = self.feels(c, place, NEAR);
        let ways = [DVec2::X, DVec2::NEG_X, DVec2::Y, DVec2::NEG_Y];
        let out = ways.map(|w| (self.across().clears(&round.of, w, 1.0)).unwrap_or(1.0));
        (self.angle.rolled, out.into_iter().fold(1.0, f64::min))
    }
}
