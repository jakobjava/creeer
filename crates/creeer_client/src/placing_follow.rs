//! How a thing aimed with G held follows the crosshair (ADR-0143): back towards the eyes from what
//! it was over, across, and down again, as a hand takes a thing over what stands between; and no
//! farther from the body than the hand has it.

use super::super::{Holding, Placing};
use super::{NEARLY, SHORT};
use creeer_math::glam::{DQuat, DVec3};
use creeer_server::Connection;

/// How fast it follows the crosshair across (m/s), slowing to it (1/s); and back towards the eyes
/// and out again (m/s). It goes across over what is no higher than this over it (m).
const ACROSS: f64 = 2.0;
const NEARS: f64 = 20.0;
const DRAWN: f64 = 1.5;
const STEP: f64 = 0.02;
/// Brought nearer for the hand to have it, it goes out again so fast as the hand has it (m/s).
const FARTHER: f64 = 0.4;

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
    /// Whether it has as good as not set out yet: it goes straight to where it is aimed.
    pub(super) fn sets_out(&self, body: DVec3, up: DVec3) -> bool {
        (self.laying).is_some_and(|l| l.over(self.spot - body, self.turn, up) < 1.0 - NEARLY)
    }

    /// Follows for `dt` to where it is aimed, held `so` (its turn, and whether the player leant it).
    /// (Straight there, what had been aimed past the bench's edge came up through its top, and a
    /// knife levered two of its boards apart; 2026-12-25.)
    pub(in super::super) fn follows(&mut self, dt: f64, c: &Connection, so: (DQuat, bool)) {
        if self.done || !(self.aiming || self.round.moves) {
            return;
        }
        let Some(body) = c.avatar().map(|a| a.position) else {
            return;
        };
        let up = body.normalize();
        let eye = self.aim.0;
        let so = if self.aiming { so } else { (self.turn, so.1) };
        let goal = drawn_in(self.aim, self.spot, (body, up), self.round.nearer);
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
        let Some((way, (spot, turn))) =
            (rests(way).map(|r| (way, r))).or_else(|| rests(goal).map(|r| (goal, r)))
        else {
            self.round.moves = false;
            return;
        };
        let (far, r) = ((spot - eye).length(), &mut self.round);
        let now = was - r.back;
        if straight {
            r.back = 0.0;
        } else if far < now - STEP {
            // Higher than it is held: up to that first.
            r.back += (DRAWN * dt).min(now - far);
            r.moves = true;
            return;
        } else {
            r.back = (far - now - DRAWN * dt).max(0.0);
        }
        r.way = way;
        r.moves = r.back > 0.0 || way.angle_between(goal) > 1e-3;
        (self.spot, self.turn) = (spot, turn);
    }

    /// Where it is held on its way there: before its place, as the eyes see it.
    pub(in super::super) fn over_way(&self) -> DVec3 {
        self.spot + (self.aim.0 - self.spot).normalize_or_zero() * self.round.back
    }
}

impl Holding {
    /// Aimed on and on, a tool goes no farther than the hand has it.
    pub(super) fn keeps_near(&mut self, c: &Connection, animator: &crate::animate::Animator) {
        let grip = (self.load.and_then(|id| c.items.get(&id))).and_then(|l| l.grip);
        let (Some(p), Some(grip), Some(body)) = (&mut self.placing, grip, c.avatar()) else {
            return;
        };
        let dt = p.round.dt;
        if !p.aiming || p.laying.is_none() || p.rolled.is_none() {
            return;
        }
        let up = body.position.normalize();
        let forward = p.aim.1.reject_from(up).normalize_or(DVec3::X);
        let out = (p.spot - body.position).reject_from(up).normalize_or_zero();
        let short = |on: f64| {
            let work = crate::animate::Work {
                round: p.round.rolled,
                twist: p.round.twist,
                ..crate::work_view::gripped(p.spot + out * on + p.turn * grip, p.turn, 0.014)
            };
            animator.lacks((body.position, up, forward), &work)
        };
        let now = short(0.0);
        // (Only if that helps: at a shoulder's end it was drawn back to the hip.)
        if now > 0.5 * SHORT && short(-2.0 * SHORT) < now - 0.5 * SHORT {
            p.round.nearer += now;
        } else if p.round.nearer > 0.0 && short(SHORT) < 0.5 * SHORT {
            p.round.nearer = (p.round.nearer - FARTHER * dt).max(0.0);
        }
    }
}
