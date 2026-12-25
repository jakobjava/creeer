//! How a tool is laid down in the first place: turned the way the arm has it easiest (ADR-0139),
//! the player stepping up to there first if it is out of reach (ADR-0144).

use super::super::{Holding, StepsUp, down_to};
use super::follow::drawn_in;
use super::{SETS_OUT, SHORT};
use crate::animate::Lain;
use crate::holding::stepping_up::LOW;
use creeer_math::glam::{DQuat, DVec3};
use creeer_render::Camera;
use creeer_server::Connection;
use std::f64::consts::TAU;
use std::time::Instant;

/// How often its place is brought nearer for the hand to have it.
const NEARER: u32 = 3;
/// No nearer to the middle of the body than this (m, level).
const NEAREST: f64 = 0.4;
/// The ways round tried with the trunk turned to it.
const WAYS: u32 = 8;
/// Stepping up, they look again this often (s).
const LOOKS: f64 = 0.1;

impl Holding {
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
        let (Some(p), Some((_, up)), Some(me)) = (&mut self.placing, c.hold_origin(), c.avatar())
        else {
            return;
        };
        if !p.tool || p.done || p.grasps.is_empty() {
            return;
        }
        let forward = p.aim.1.reject_from(up).normalize_or(DVec3::X);
        let low = me.position - up * down_to(me.position, p.spot);
        let body = (low, up, forward);
        if p.rolled.is_some() {
            if p.laying.is_none() {
                p.turns_on(c, animator, body);
                self.orientation = p.turn;
                let goes = p.lets_go && !p.is_turning();
                if goes {
                    (p.aiming, p.lets_go, p.since) = (false, false, Instant::now());
                }
            }
            return;
        }
        let since = p.looked.elapsed().as_secs_f64();
        if p.far && since < LOOKS && !p.steps.is_near(c, p.spot) {
            return;
        }
        let ((eye, way), sides, was) = (p.aim, p.sides.clone(), p.round.rolled);
        let grasp = p.grasps[p.round.grasp];
        let rests = |way: DVec3, turn| c.resting_spot(eye, way, (turn, false), &sides);
        // (From where it is aimed: `spot` may be the nearer place found for it a moment ago, and
        // told from there it was laid at the far one again, out of the hand.)
        let spot = rests(way, p.turn).map_or(p.spot, |(aimed, _)| aimed);
        let lays =
            |spot: DVec3, flats: &[DQuat]| animator.lays(body, flats, &|turn| grasp.on(spot, turn));
        let Some(mut lain) = lays(spot, &sides.lying(p.turn, up)) else {
            p.rolled = Some(was);
            return;
        };
        p.looked = Instant::now();
        // (As it sets out it is not turned so yet at all.)
        let gone = (p.laying.as_ref()).map_or(0.0, |l| l.over(p.spot - me.position, p.turn, up));
        p.far = p.steps.on(lain.short, since.min(LOOKS), c, spot);
        if p.far {
            // (Held as it is to lie from the first step on: turned so only when they had come there,
            // the wrist flicked round and the hand was 10 cm off it.)
            if gone < SETS_OUT {
                (p.round.turn, p.round.rolled) = (lain.turn, lain.roll);
            }
            return;
        }
        // (Not bent straight over to it: the trunk turned with it, a shoulder reaches farther down. At
        // a bench it is brought nearer first: turned so at the end of the arm's reach, the hand came
        // after it by 10 cm.)
        let down = down_to(me.position, spot) > LOW;
        let twists = |lain: Lain, spot: DVec3| {
            if lain.short < SHORT {
                return lain;
            }
            let ways = (0..WAYS).filter_map(|k| {
                let round = DQuat::from_axis_angle(up, TAU * f64::from(k) / f64::from(WAYS));
                let turn = (round * lain.turn).normalize();
                animator.lays_so(body, (turn, &grasp.on(spot, turn)), Some(0.0))
            });
            let best = ways.min_by(|a, b| a.uneasy.total_cmp(&b.uneasy));
            best.filter(|b| b.short < lain.short).unwrap_or(lain)
        };
        if down {
            lain = twists(lain, spot);
        }
        // As far off as the hand gets with it, if it was aimed farther (on its own it glided the
        // rest of the way; 2026-12-24).
        let Some(mut place) = rests(way, lain.turn) else {
            p.rolled = Some(was);
            return;
        };
        let (mut nearer, mut by) = (0.0, 0.0);
        for _ in 0..NEARER {
            if lain.short < SHORT {
                break;
            }
            let level = (place.0 - me.position).reject_from(up).length();
            by += (lain.short + SHORT).min((level - NEAREST).max(0.0));
            let to = drawn_in((eye, way), place.0, (me.position, up), by);
            let Some(to) = rests(to, lain.turn) else {
                break;
            };
            let Some(so) = lays(to.0, &[to.1]) else {
                break;
            };
            let so = if down { twists(so, to.0) } else { so };
            if so.short >= lain.short {
                break; // (That helps nothing: it stays where it was aimed.)
            }
            (nearer, place, lain) = (by, to, so);
        }
        if lain.short >= SHORT {
            lain = twists(lain, place.0);
        }
        p.round.nearer = nearer;
        self.orientation = lain.turn;
        if gone < SETS_OUT {
            (p.round.turn, p.round.rolled) = (place.1, lain.roll);
        }
        p.round.twists = lain.twist;
        p.lies(place, lain.roll, (me.position, up));
        p.steps = StepsUp::default();
    }
}
