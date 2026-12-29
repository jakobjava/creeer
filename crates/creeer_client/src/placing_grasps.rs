//! Turning a tool all the way round as it is put down (ADR-0144): in the hand as far as a wrist
//! goes; then it is set down where it is, taken by another place, the bar that is nearest or the
//! same one from its other side, and turned on. (Held by its handle alone, a saw could lie 3 to 8
//! of 24 ways round before the player, and told them to walk; the user, 2026-12-25: "i cant seem
//! to rotate it at all".)

use super::super::Placing;
use super::{NOTCH, SHORT, TURNS};
use crate::animate::{Animator, Lain, Work};
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Part;
use creeer_server::Connection;
use std::f64::consts::PI;

/// A bar a hand closes on is so thick at least and at most, and so long at least (m, half).
const THICK: (f64, f64) = (0.006, 0.03);
const LONG: f64 = 0.04;
/// One longer than this (m, half) is taken nearer its ends as well: this far out (of that).
const ENDS: f64 = 0.15;
const TOWARD_END: f64 = 0.6;
/// How far on (notches) another place is asked for how far the hand turns it from there, and how
/// many ways are tried a frame.
const AHEAD: [f64; 3] = [1.0, 3.0, 6.0];
const TRIED: u32 = 2;
/// How long the hand takes from one place to the other (s), and so much longer than the trunk
/// turns with it (s: that went on when the hand was to be there, and it was 6 cm off); how near what it lays is to its
/// place by then (m).
const SHIFTS: f64 = 0.38;
const AFTER: f64 = 0.3;
const RESTS: f64 = 0.004;
/// How uneasy it is to have the hand far ahead of the body, and over on its other side (m, squared):
/// the arm hides what it lays. (It took the saw by its far end, across the player's view.) And to
/// take it by a place that turns it but a notch on.
const AWAY: f64 = 6.0;
const ACROSS: f64 = 12.0;
const SOON: f64 = 6.0;
/// And by one that does not turn it on easily; and to go over to that from the one it has.
const STRAINS: f64 = 400.0;
const CHANGES: f64 = 10.0;
/// So nearly turned as it is to be (rad), it is set down for that.
const TURNED: f64 = 0.02;

/// A place a hand takes a tool by: where (the tool's frame, m), how a handle there would lie off
/// how its own does, how thick that is (m), and whether it lies slantwise in the fist.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Grasp {
    at: DVec3,
    way: DQuat,
    radius: f64,
    slant: bool,
    /// How far off its own handle, if this is not how it is carried.
    off: Option<DVec3>,
}

impl Grasp {
    /// The places of a tool of `parts` carried by `grip`: that first.
    pub(crate) fn of(parts: &[Part], grip: DVec3) -> Vec<Self> {
        let slant = matches!(
            crate::people_held::carried(parts, grip),
            crate::animate::Hold::Slant(_)
        );
        let own = Self {
            at: grip,
            way: DQuat::IDENTITY,
            radius: crate::people_held::haft(parts, grip),
            slant,
            off: None,
        };
        let by = |at: DVec3, way: DQuat, radius: f64, slant: bool| Self {
            at,
            way,
            radius,
            slant,
            off: Some(at - grip),
        };
        let mut all = vec![own];
        if slant {
            all.push(by(grip, own.way, own.radius, false));
        }
        for part in parts {
            let local = part.turn.conjugate() * (grip - part.at);
            if (local.abs() - part.half).max_element() < 1e-3 {
                continue; // (Its own handle.)
            }
            let long = [DVec3::X, DVec3::Y, DVec3::Z]
                .into_iter()
                .max_by(|a, b| a.dot(part.half).total_cmp(&b.dot(part.half)))
                .unwrap_or(DVec3::X);
            let (half, thin) = (long.dot(part.half), part.half - long * part.half);
            let thick = thin.max_element();
            let thinnest = (thin + long).min_element();
            if half < LONG || thinnest < THICK.0 || thick > THICK.1 {
                continue; // (No bar, or a blade.)
            }
            let along = part.turn * long;
            let way = DQuat::from_rotation_arc(DVec3::X, along);
            let out = if half > ENDS { TOWARD_END * half } else { 0.0 };
            let places = if out > 0.0 {
                &[0.0, -1.0, 1.0][..]
            } else {
                &[0.0]
            };
            all.extend((places.iter()).map(|k| by(part.at + along * (out * k), way, thick, false)));
        }
        // Each from its other side as well, the thumb the other way.
        let round = DQuat::from_rotation_z(PI);
        let other: Vec<_> = (all.iter())
            .map(|g| by(g.at, (g.way * round).normalize(), g.radius, g.slant))
            .collect();
        all.extend(other);
        all
    }

    /// A hand there on the tool with its middle at `spot`, turned `turn`.
    pub(crate) fn on(&self, spot: DVec3, turn: DQuat) -> Work {
        let there = spot + turn * self.at;
        Work {
            slant: self.slant,
            taken: self.off.map(|off| (off, self.way)),
            ..crate::work_view::gripped(there, (turn * self.way).normalize(), self.radius)
        }
    }
}

/// The hand on its way to another place, that rolled so far round there (rad), for so long (0 to 1).
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Regrip {
    pub to: usize,
    roll: f64,
    /// How far the trunk is to turn with it (rad).
    twist: f64,
    pub gone: f64,
}

impl Regrip {
    pub(in super::super) fn roll(&self) -> f64 {
        self.roll
    }
}

/// The places looked at for one to turn it on by: how many by now, and the best: how uneasy it is,
/// which, and how the hand comes to it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seek {
    looked: usize,
    /// Where it rests turned so many notches on, once that is asked for (`AHEAD`; first: as it is).
    rests: [Option<Option<(DVec3, DQuat)>>; 4],
    best: Option<(f64, usize, Lain)>,
}

impl Placing {
    /// Whether it is being turned on by the wheel yet.
    pub(in super::super) fn is_turning(&self) -> bool {
        self.round.notches != 0.0 || self.round.regrip.is_some()
    }

    /// Turns it on over its place as the wheel has asked, with the place the hand has it by or
    /// by another. `body`: its middle as low as it goes for it, its up, and the way it faces.
    pub(super) fn turns_on(
        &mut self,
        c: &Connection,
        animator: &Animator,
        body: (DVec3, DVec3, DVec3),
    ) {
        if self.round.regrip.is_some() || self.round.notches == 0.0 {
            return;
        }
        let up = body.1;
        let (eye, sides) = (self.aim.0, self.sides.clone());
        let way = self.nearer_by(self.round.nearer, c, (self.turn, false), (body.0, up));
        let turned = |from: DQuat, by: f64| (DQuat::from_axis_angle(up, by) * from).normalize();
        let rests = |turn: DQuat| c.resting_spot(eye, way, (turn, false), &sides);
        // How a hand has it by `grasp`, if it can lie so where it is aimed.
        let has = |grasp: &Grasp, rest: Option<(DVec3, DQuat)>, was: Option<f64>| {
            let (spot, turn) = rest?;
            let work = grasp.on(spot, turn);
            let mut lain = animator.lays_so(body, (turn, &work), was)?;
            let hand = (work.grip.position - body.0).reject_from(up);
            let left = up.cross(body.2).dot(hand).max(0.0);
            lain.uneasy += AWAY * hand.length_squared() + ACROSS * left * left;
            Some((lain, spot))
        };
        let good = |lain: &Lain| lain.able && lain.short < SHORT;
        let mut tried = 0;
        // On as it is held.
        if self.round.seek.is_none() {
            while self.round.notches != 0.0 && tried < 2 {
                tried += 1;
                let step = self.round.notches.clamp(-1.0, 1.0);
                let to = turned(self.turn, step * NOTCH);
                let was = self.rolled.unwrap_or(self.round.rolled);
                match has(&self.grasps[self.round.grasp], rests(to), Some(was)) {
                    Some((lain, spot)) if good(&lain) => self.lies_so(&lain, spot, step),
                    _ => {
                        self.round.seek = Some(Seek::default());
                        break;
                    }
                }
            }
            return;
        }
        // No farther so: by which other place it is easiest. (It is turned as far as it goes
        // meanwhile.)
        let mut seek = self.round.seek.unwrap_or_default();
        let on = self.round.notches.signum() * NOTCH;
        while tried < TRIED
            && let Some(grasp) = self.grasps.get(seek.looked)
        {
            let k = seek.looked;
            seek.looked += 1;
            tried += 1;
            let mine = (k == self.round.grasp).then(|| self.rolled.unwrap_or(self.round.rolled));
            let (now, held) = (self.turn, &mut seek.rests);
            let mut at = |k: usize| {
                let ahead = if k == 0 { 0.0 } else { AHEAD[k - 1] };
                *held[k].get_or_insert_with(|| rests(turned(now, on * ahead)))
            };
            let Some((next, _)) = has(grasp, at(1), mine) else {
                continue;
            };
            // (A joint past its range costs more than any of this, a hand not on it still more:
            // `lays_so`.)
            let mut found = (STRAINS + next.uneasy, k, next);
            if mine.is_none() {
                tried += 1;
                let Some((here, _)) = has(grasp, at(0), None) else {
                    continue;
                };
                found = (STRAINS + CHANGES + next.uneasy.max(here.uneasy), k, here);
                if good(&next) && good(&here) {
                    let mut on_by = AHEAD[0];
                    for (k, ahead) in AHEAD.iter().enumerate().skip(1) {
                        tried += 1;
                        let far = has(grasp, at(k + 1), Some(here.roll));
                        if !far.is_some_and(|(l, _)| good(&l)) {
                            break;
                        }
                        on_by = *ahead;
                    }
                    found = (here.uneasy + next.uneasy + SOON / on_by, k, here);
                }
            }
            if seek.best.is_none_or(|b| found.0 < b.0) {
                seek.best = Some(found);
            }
        }
        let turns = self.round.turn.angle_between(self.turn) > TURNED;
        if seek.looked < self.grasps.len() || turns {
            self.round.seek = Some(seek);
            return;
        }
        self.round.seek = None;
        let Some((_, to, lain)) = seek.best else {
            self.round.notches = 0.0; // (There is nothing to lay it on so.)
            return;
        };
        if to == self.round.grasp {
            // (No place is better: on by this one, as well as an arm has it.)
            let step = self.round.notches.clamp(-1.0, 1.0);
            let to = rests(turned(self.turn, step * NOTCH));
            self.lies_so(&lain, to.map_or(self.spot, |t| t.0), step);
            return;
        }
        self.round.regrip = Some(Regrip {
            to,
            roll: lain.roll,
            twist: lain.twist,
            gone: 0.0,
        });
    }

    /// It is to lie turned `step` notches farther, at `spot`, the hand having it as `lain` says.
    fn lies_so(&mut self, lain: &Lain, spot: DVec3, step: f64) {
        (self.turn, self.spot) = (lain.turn, spot);
        self.rolled = Some(lain.roll);
        self.round.twists = lain.twist;
        self.round.notches -= step;
    }

    /// The hand goes on to the other place for `dt`, once what it lets go of is at rest.
    pub(super) fn regrips(&mut self, dt: f64) {
        let r = &mut self.round;
        let Some(mut grip) = r.regrip.take() else {
            return;
        };
        if r.over < RESTS {
            // (Not before it is let go of: the trunk turned away from under the hand.)
            let trunk = (grip.twist - r.twist).abs() / TURNS;
            r.twists = grip.twist;
            let left = (SHIFTS * (1.0 - grip.gone)).max(trunk + AFTER * (1.0 - grip.gone));
            grip.gone += (1.0 - grip.gone) * dt / left.max(dt);
        }
        if grip.gone < 1.0 {
            r.regrip = Some(grip);
            return;
        }
        (r.grasp, r.rolled, self.rolled) = (grip.to, grip.roll, Some(grip.roll));
    }
}
