//! A file held in the hand (`work_view.rs`, ADR-0158): it is where the hand has it and at the angle the
//! hand has it, whatever the wood is like. The mouse moves it right, left, up and down as it is seen,
//! the wheel rolls it about its own length; what it meets stops it, and it slides along that. The
//! button held, it is pressed on with the side that met something and drawn to and fro, and takes only
//! what is under that side. (It was laid by the wood, flat on whatever face it was over: a spike could
//! not be filed off straight; the user, 2026-12-29: "the file should be independent of the piece (and
//! the controls should not be relative to the piece)".)

#[path = "work_filing.rs"]
mod filing;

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

/// The file, seen along itself: x is to the right of them, y up.
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    /// The blade as it is with its broad side out.
    blade: Blade,
    /// The middle of it where it is over the work, and the ways it is seen by (the world).
    pub at: DVec3,
    along: DVec3,
    right: DVec3,
    up: DVec3,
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
}

/// How a file is held: kept as it is from one place to the next.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Angle {
    rolled: f64,
    on_edge: bool,
}

/// What is round it, seen along it from where it is, and whose that is.
struct Round {
    whose: Vec<EntityId>,
    of: Vec<Outline>,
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
        let mut f = Self {
            blade,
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
        };
        // (Aimed at from before it, a face has no side here: over it then.)
        let off = -DVec2::new(into.dot(f.right), into.dot(up));
        let off = off.try_normalize().filter(|_| off.length() > 0.3);
        let off = off.unwrap_or(DVec2::Y);
        let ways = [0, 2, 1, 3].map(|k| (k, f.way_of(k).dot(-off)));
        let best = ways
            .into_iter()
            .reduce(|a, b| if b.1 > a.1 + 0.02 { b } else { a });
        f.side = best.map_or(0, |b| b.0);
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
        self.at + self.way_in() * (self.half().1 - HAIR)
    }

    /// The tool's turn and where its grip is, `place` of the blade's length over the work.
    pub(super) fn tool(&self, place: f64) -> (DQuat, DVec3) {
        let e = &self.blade.edge;
        let frame = |along: DVec3, out: DVec3| DMat3::from_cols(along, out, along.cross(out));
        let out = self.world(self.way_of(0));
        let turn = frame(self.along, out) * frame(e.along, e.out).transpose();
        let there = e.at - e.out * (0.5 * e.thick) + e.along * place;
        let turn = DQuat::from_mat3(&turn).normalize();
        (turn, self.at - turn * (there - self.blade.grip))
    }

    /// What is `near` it (m), seen along it from where it is.
    fn feels(&self, c: &Connection, place: f64, near: f64) -> Round {
        let (poses, load) = (c.poses_shared(), c.own_load());
        let half = 0.5 * self.blade.edge.length;
        let mut round = Round {
            whose: Vec::new(),
            of: Vec::new(),
        };
        for (id, solid) in &c.solids {
            let Some(pose) = poses
                .get(id)
                .filter(|_| Some(*id) != load && !solid.is_sheet())
            else {
                continue;
            };
            let Some((lo, hi)) = solid.bounds() else {
                continue;
            };
            let size = lo.abs().max(hi.abs()).length();
            if (pose.position - self.at).length() > size + near + 2.0 * half {
                continue;
            }
            let own = pose.orientation.inverse();
            let seen = Seen {
                from: own * (self.at - pose.position),
                along: own * self.along,
                x: own * self.right,
                y: own * self.up,
                ends: (-half - place, half - place),
            };
            let of = solid.outlines(&seen, near);
            round.whose.extend(of.iter().map(|_| *id));
            round.of.extend(of);
        }
        round
    }

    /// It goes `by`, sliding along what it meets: what it is pushed against is minded.
    fn slides(&mut self, bar: &mut Across, round: &[Outline], by: DVec2) {
        let (mut left, mut last) = (by, None::<DVec2>);
        for _ in 0..4 {
            let Some(Stop { share, normal, .. }) = bar.meets(round, left) else {
                bar.at += left;
                return;
            };
            bar.at += left * share + normal * SKIN;
            let kept = left * (1.0 - share);
            let against = kept.dot(normal).min(0.0);
            self.pushed += normal * against;
            left = kept - normal * against;
            if last.is_some_and(|n| left.dot(n) < 0.0) {
                return;
            }
            last = Some(normal);
        }
    }

    /// Rolled by `by` where it is; what is in its way there it gives way to, the shortest way, or it
    /// is not rolled.
    fn rolls_by(&mut self, bar: &mut Across, round: &[Outline], by: f64) -> bool {
        let was = self.angle.rolled;
        self.angle.rolled += by;
        bar.out = self.way_of(0);
        let back = -self.way_of(self.side);
        let ways = [back, DVec2::Y, DVec2::X, DVec2::NEG_X, DVec2::NEG_Y];
        let free = (ways.into_iter())
            .filter_map(|way| Some((way, bar.clears(round, way, GIVES)?)))
            .reduce(|a, b| if b.1 < a.1 - SKIN { b } else { a });
        let Some((way, far)) = free else {
            self.angle.rolled = was;
            bar.out = self.way_of(0);
            return false;
        };
        bar.at += way * if far > 0.0 { far + SKIN } else { 0.0 };
        true
    }

    /// The side it is pressed with is the one it was pushed against something with.
    fn takes_side(&mut self) {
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
        self.goes = (self.goes + by).clamp_length_max(NEAR);
    }

    /// The hand rolls it by so many notches.
    pub(super) fn notched(&mut self, notches: f64) {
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
        self.goes = DVec2::ZERO;
        self.left = if held && near { COMES } else { 0.0 };
        self.on = None;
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
        let mut bar = self.across();
        let turn = self.rolls.clamp(-ROLLED * dt, ROLLED * dt);
        if turn.abs() > 1e-9 {
            self.rolls = if self.rolls_by(&mut bar, &round.of, turn) {
                self.rolls - turn
            } else {
                0.0
            };
        }
        let step = (self.goes * (FOLLOWS_HAND * dt).min(1.0)).clamp_length_max(MOVED * dt);
        self.goes -= step;
        self.pushed *= (1.0 - FORGETS * dt).max(0.0);
        self.slides(&mut bar, &round.of, step);
        self.takes_side();
        self.at += self.world(bar.at);
    }

    /// A frame of it, pressed on: as far as the wood lets it.
    fn presses(&mut self, dt: f64, round: &Round) {
        let (bar, way) = (self.across(), self.way_of(self.side));
        let far = (PRESSED * dt).min(self.left);
        self.on = None;
        let met = bar.meets(&round.of, way * (far + 2.0 * SKIN));
        let gone = met.map_or(far, |s| (s.share * (far + 2.0 * SKIN) - SKIN).max(0.0));
        self.at += self.world(way * gone);
        self.left -= gone;
        if let Some(stop) = met {
            (self.on, self.left) = (Some(round.whose[stop.of]), FREE);
        }
    }

    /// Whether there is anything near before the side it is pressed with.
    fn near(&self, round: &Round) -> bool {
        let way = self.way_of(self.side);
        self.across().meets(&round.of, way * COMES).is_some()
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
