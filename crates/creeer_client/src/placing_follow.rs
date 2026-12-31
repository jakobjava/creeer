//! How a thing aimed with G held follows the crosshair (ADR-0143): back towards the eyes from what
//! it was over, across, and down again, as a hand takes a thing over what stands between; and no
//! farther from the body than the hand has it.

use super::super::{Holding, Home, Placing, StepsUp, down_to};
use super::{SETS_OUT, SHORT};
use creeer_math::glam::{DQuat, DVec3};
use creeer_server::Connection;
use creeer_server::client::Rests;
use creeer_sim::reach;
use std::time::Instant;

/// How fast it follows the crosshair across (m/s), slowing to it (1/s); and back towards the eyes
/// and out again (m/s). It goes across over what is no higher than this over it (m).
const ACROSS: f64 = 2.0;
const NEARS: f64 = 20.0;
const DRAWN: f64 = 1.5;
const STEP: f64 = 0.02;
/// Brought nearer for the hand to have it, it goes out again so fast as the hand has it (m/s).
const FARTHER: f64 = 0.4;
/// The crosshair turned by less than this (rad) has not been moved on.
const STILL: f64 = 1e-4;
/// On the ground (gone down for it so far, m) nothing is laid nearer to the middle of the body than
/// this (m, level); and so far before it, if there is nowhere where they look.
const LOW: f64 = 0.3;
const FEET: f64 = 0.5;
const BEFORE: f64 = 0.55;
/// From so far over that to so much higher (m) there is to be nothing, and so far either side of it
/// (m); else it is laid nearer, by so many times so much (m).
const OVER_IT: (f64, f64) = (0.05, 1.0);
const WIDE: f64 = 0.07;
const NEARER: (u32, f64) = (6, 0.08);

/// The way from the eyes to `nearer` the body than where the way of `aim` comes to the height of
/// `spot`.
pub(super) fn drawn_in(
    aim: (DVec3, DVec3),
    spot: DVec3,
    (body, up): (DVec3, DVec3),
    nearer: f64,
) -> DVec3 {
    let (eye, way) = aim;
    let down = way.dot(up);
    if nearer <= 0.0 || down > -0.05 {
        return way;
    }
    let at = eye + way * ((spot - eye).dot(up) / down).max(0.0);
    let back = (body - at).reject_from(up);
    let to = at + back.normalize_or_zero() * nearer.min(back.length());
    (to - eye).normalize_or(way)
}

impl Placing {
    /// The way from the eyes to `nearer` the body than where it is aimed, held `so`: at the height
    /// it lies at there. (At the height of where it was before, a knife that had been over the
    /// ground stayed under the bench with the crosshair back on its top.)
    pub(super) fn nearer_by(
        &self,
        nearer: f64,
        c: &Connection,
        so: (DQuat, bool),
        body: (DVec3, DVec3),
    ) -> DVec3 {
        let (eye, way) = self.aim;
        if nearer <= 0.0 {
            return way;
        }
        let there = c.resting_spot(eye, way, so, &self.sides);
        drawn_in(self.aim, there.map_or(self.spot, |t| t.0), body, nearer)
    }

    /// Whether it has as good as not set out yet: it goes straight to where it is aimed. (Held out
    /// by a player stepping up it has: its place 9 cm nearer all at once, it leapt out of the hand.)
    pub(super) fn sets_out(&self, body: DVec3, up: DVec3) -> bool {
        (self.laying).is_some_and(|l| l.over(self.spot - body, self.turn, up) < SETS_OUT)
    }

    /// Follows for `dt` to where it is aimed, held `so` (its turn, and whether the player leant it).
    /// `real`: where it is, on its way there itself. Whether it is to lie so now.
    /// (Straight there, what had been aimed past the bench's edge came up through its top, and a
    /// knife levered two of its boards apart; 2026-12-25.)
    pub(in super::super) fn follows(
        &mut self,
        dt: f64,
        c: &Connection,
        so: (DQuat, bool),
        real: DVec3,
    ) -> bool {
        if self.done || !(self.aiming || self.round.moves) {
            return false;
        }
        let Some(body) = c.avatar().map(|a| a.position) else {
            return false;
        };
        let up = body.normalize();
        let eye = self.aim.0;
        self.round.taken = c.vice_taken(self.aim, so.0);
        let so = if self.aiming { so } else { (self.turn, so.1) };
        let goal = self.nearer_by(self.round.nearer, c, so, (body, up));
        let rests = |way: DVec3| c.resting_spot(eye, way, so, &self.sides);
        let straight = self.sets_out(body, up);
        let was = (self.spot - eye).length();
        let off = self.round.way.angle_between(goal);
        let step = (off * (1.0 - creeer_math::det::exp(-NEARS * dt))).min(ACROSS * dt / was);
        let way = if straight || off < 1e-4 {
            goal
        } else {
            let axis = self.round.way.cross(goal).normalize_or(up);
            (DQuat::from_axis_angle(axis, step) * self.round.way).normalize()
        };
        // (Nothing there within reach: past it, if there is where it is aimed.)
        // (Nor in under what stands between.)
        let out = way.reject_from(up).normalize_or_zero();
        let passes = rests(way).filter(|r| straight || open_above(c, r.0, (up, out)));
        let Some((way, (spot, turn))) =
            (passes.map(|r| (way, r))).or_else(|| rests(goal).map(|r| (goal, r)))
        else {
            self.round.moves = false;
            return false;
        };
        let (far, r) = ((spot - eye).length(), &mut self.round);
        let now = was - r.back;
        if straight {
            r.back = 0.0;
        } else if far < now - STEP {
            // Higher than it is held: up to that first.
            r.back += (DRAWN * dt).min(now - far);
            r.moves = true;
            return false;
        } else if far < was - STEP && (real - eye).length() > far + STEP {
            // (And it itself, a tenth of a second behind: cutting the corner, a knife came up under
            // the bench's edge.)
            r.moves = true;
            return false;
        } else {
            r.back = (far - now - DRAWN * dt).max(0.0);
        }
        r.way = way;
        r.moves = r.back > 0.0 || way.angle_between(goal) > 1e-3;
        (self.spot, self.turn) = (spot, turn);
        self.home = Home::at(c, (eye, way), so.0, &self.sides);
        true
    }

    /// Where it is held on its way there: before its place, as the eyes see it.
    pub(in super::super) fn over_way(&self) -> DVec3 {
        self.spot + (self.aim.0 - self.spot).normalize_or_zero() * self.round.back
    }
}

/// Whether nothing is over `at`, as wide as a hand's breadth across `out`.
fn open_above(c: &Connection, at: DVec3, (up, out): (DVec3, DVec3)) -> bool {
    let side = up.cross(out) * WIDE;
    [-side, DVec3::ZERO, side].iter().all(|side| {
        c.aim_skipping(at + up * OVER_IT.0 + *side, up, OVER_IT.1, c.own_load())
            .is_none()
    })
}

/// What is met so far to either side of the crosshair (rad: 2 cm at a bench), so much higher (m),
/// has a gap there that nothing is put down through. (With 10 cm nearer the side of a board in the gap to
/// the next was none, but a place with something over it: it was drawn in to the full vice before
/// the bench, and stayed in the hand; 2026-12-26.)
const GAP: f64 = 0.02;
const OVER: f64 = 0.003;

/// The way from the eyes of `aim` to put something down along, if there is somewhere within reach
/// there: no nearer to the feet than a hand turns it on the ground. Held `turn`ed so it may go in a
/// vice there: then that is it. (Through its open mouth the ground is met.)
pub(in super::super) fn aimed(
    c: &Connection,
    (eye, way): (DVec3, DVec3),
    (turn, sides): (DQuat, &Rests),
) -> Option<DVec3> {
    if Home::at(c, (eye, way), turn, sides).is_some() || c.vice_taken((eye, way), turn) {
        return Some(way);
    }
    let me = c.avatar()?.position;
    let up = me.normalize();
    let meets = |way| {
        Some(
            c.aim_skipping(eye, way, reach::REACH * 2.0, c.own_load())?
                .point,
        )
    };
    let at = meets(way)?;
    // (Through a gap between a bench's boards the ground under it is met: it lies on the bench, not
    // where the ground is free. A board was laid 36 cm beside, half over the bench's end, and fell.)
    let side = way.any_orthonormal_vector();
    let gap = [
        side,
        way.cross(side),
        side + way.cross(side),
        side - way.cross(side),
    ]
    .map(DVec3::normalize)
    .into_iter()
    .find_map(|s| {
        let higher =
            |s: DVec3| meets((way + s * GAP).normalize()).filter(|p| (p - at).dot(up) > OVER);
        higher(s).and(higher(-s))
    });
    if let Some(rim) = gap.filter(|p| reach::within(me, up, *p)) {
        let through = reach::within(me, up, at);
        return Some(if through {
            way
        } else {
            (rim - eye).normalize()
        });
    }
    if !reach::within(me, up, at) {
        return None;
    }
    let level = (at - me).reject_from(up);
    let ahead = way.reject_from(up).normalize_or(DVec3::X);
    let out = level.normalize_or(ahead);
    // (Behind the heels it is as good as before the toes.)
    let out = if out.dot(ahead) < 0.0 { ahead } else { out };
    let farther = if down_to(me, at) < LOW {
        0.0
    } else {
        (FEET - level.length()).max(0.0)
    };
    // (A hand lays a thing down from above: not where the bench they stand at is over it. From
    // under there a knife came up through its top.)
    let free = |by: &f64| open_above(c, at + out * *by, (up, out));
    let nearer = (1..=NEARER.0).map(|k| -f64::from(k) * NEARER.1);
    let by = [1.0, 0.75, 0.5, 0.25, 0.0].map(|part| farther * part);
    let by = by.into_iter().chain(nearer).find(free)?;
    Some((at + out * by - eye).normalize_or(way))
}

/// The way to the ground just before the player, if there is any: where what is held is laid if
/// there is nowhere within reach where they look. (It was let go at the hip: "the saw just drops
/// to my feet randomly"; the user, 2026-12-25.)
pub(in super::super) fn before_them(c: &Connection, (eye, way): (DVec3, DVec3)) -> Option<DVec3> {
    let me = c.avatar()?.position;
    let up = me.normalize();
    let ahead = way.reject_from(up).try_normalize()?;
    let feet = me - up * creeer_sim::character::heights().0;
    let way = (feet + ahead * BEFORE - eye).normalize();
    aimed(c, (eye, way), (DQuat::IDENTITY, &Rests::default()))
}

/// Slower than this (m/s) someone who walked has come to a stand.
const STANDS: f64 = 0.1;

impl Placing {
    /// The player walks on their own.
    pub(crate) fn walked(&mut self) {
        self.round.walks = true;
    }

    /// It is aimed so now, if there is somewhere to put it there.
    pub(in super::super) fn aims(&mut self, (eye, way): (DVec3, DVec3), c: &Connection) {
        // (After the crosshair as they step up to it, their eyes leaning on ahead, a sheet for the
        // bench before them went over that and was let go behind it.)
        let looks = way.angle_between(self.round.looks) > STILL;
        if !self.tool && !looks && !self.round.walks {
            return;
        }
        let body = c.avatar().map_or(eye, |a| a.position);
        let went = (body - std::mem::replace(&mut self.round.stood, body)).length();
        self.round.walks &= went > STANDS * self.round.dt;
        if looks {
            self.round.looks = way;
            // (Not where the eyes stay on its place as they step up to it.)
            if self.steps.way == DVec3::ZERO {
                (self.round.aimed, self.steps) = (Instant::now(), StepsUp::default());
                self.round.steps = true;
            }
        }
        if let Some(way) = aimed(c, (eye, way), (self.turn, &self.sides)) {
            if !self.tool {
                // (From where the eyes are now it goes on from where it had come to. From its
                // middle, a blank on its way to a vice hung back over the bench for as long as the
                // view moved: that is 10 cm over the mouth, or laid farther in; 2026-12-26.)
                let (was, r) = (self.aim.0, &mut self.round);
                let on = was + r.way * (self.spot - was).length();
                r.way = (on - eye).normalize_or(way);
            }
            self.aim = (eye, way);
        }
    }
}

impl Holding {
    /// Aimed on and on, a tool goes no farther than the hand has it: they step after it, and where
    /// they cannot it stays nearer.
    pub(super) fn keeps_near(&mut self, c: &Connection, animator: &crate::animate::Animator) {
        let (Some(p), Some(body)) = (&mut self.placing, c.avatar()) else {
            return;
        };
        let (me, dt) = (body.position, p.round.dt);
        let up = me.normalize();
        // (After the crosshair only: where turning it took the hand 1 cm short the player stepped
        // up, the crosshair went on with them, and they walked off after it for 4 m.
        // And once it is there: on their way to where it had been, their eyes were over the bench
        // that they had it under.)
        if p.laying.is_none() && p.round.moves {
            p.steps.way = DVec3::ZERO;
            return;
        }
        let goes = p.round.steps;
        if p.at_shaft.makes_room {
            return;
        }
        if !p.tool {
            // (In both hands: as far as the arms go from here.)
            let short = (p.spot - reach::within_arms(me, up, p.spot)).length();
            p.round.steps = goes && p.steps.on(short, dt, c, p.spot);
            return;
        }
        let Some(grasp) = p.grasps.get(p.round.grasp).copied() else {
            return;
        };
        if p.rolled.is_none() {
            return; // (How they step to there is `lay_easily`'s.)
        }
        // (A step begun is made and ended, G let go meanwhile or not. Ended by nobody, they walked
        // on for ever with the saw bound to their hand.)
        let stepping = p.steps.way != DVec3::ZERO;
        if p.laying.is_some() || p.is_turning() || !(p.aiming || stepping) {
            p.steps.way = DVec3::ZERO;
            return;
        }
        let forward = p.aim.1.reject_from(up).normalize_or(DVec3::X);
        let out = (p.spot - me).reject_from(up).normalize_or_zero();
        let low = me - up * down_to(me, p.spot);
        let short = |on: f64| {
            let work = crate::animate::Work {
                round: p.round.rolled,
                twist: p.round.twist,
                ..grasp.on(p.spot + out * on, p.turn)
            };
            animator.lacks((low, up, forward), &work)
        };
        let now = short(0.0);
        if goes && p.steps.on(now + 0.5 * SHORT, dt, c, p.spot) {
            return;
        }
        p.round.steps = false;
        if !p.aiming {
            return;
        }
        // (Turned on but not aimed anew, it stays where it is as long as the hand has it.)
        let least = if goes { 0.5 * SHORT } else { SHORT };
        // (Only if that helps: at a shoulder's end it was drawn back to the hip.)
        if now > least && short(-2.0 * SHORT) < now - 0.5 * SHORT {
            // (No faster than it follows, and not off what it is to lie on: added up from frame to
            // frame it slid off the bench's edge to the ground.)
            let nearer = p.round.nearer + now * (NEARS * dt).min(1.0);
            let to = p.nearer_by(nearer, c, (p.turn, false), (me, up));
            let lies = c.resting_spot(p.aim.0, to, (p.turn, false), &p.sides);
            if lies.is_some_and(|(spot, _)| (spot - p.spot).dot(up).abs() < LOW) {
                p.round.nearer = nearer;
            }
        } else if p.round.nearer > 0.0 && short(SHORT) < 0.5 * SHORT {
            p.round.nearer = (p.round.nearer - FARTHER * dt).max(0.0);
        }
    }
}
