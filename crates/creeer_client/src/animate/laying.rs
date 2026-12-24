//! How a hand lays a tool down (ADR-0139): turned the way on the table that the arm has it
//! easiest. (Laid as it happened to hang, the wrist was bent a quarter turn to it and the hand
//! came to rest beside the handle; the user, 2026-12-24: "twists his hand and dislocates a
//! shoulder". People choose the grip and the turn for how the hand ends up: Rosenbaum et al.
//! 1990, "end-state comfort".)

use super::arms::{Bent, Reached};
use super::hands::Hold;
use super::skeleton::trunk_turn;
use super::working::bent_after;
use super::{Animator, Work};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::{bones, heights};
use std::f64::consts::TAU;

/// The ways round tried first, on each side it lies on; how far the handle rolls in the fingers
/// either way (rad: 40 degrees); how often the steps about the best are halved after; the elbow's
/// places for each.
const WAYS: u32 = 12;
const ROLL: f64 = 0.7;
const HALVED: u32 = 2;
const ELBOWS: u32 = 6;
/// How uneasy it is a metre short of the handle, and turned a radian from how it was carried
/// (squared).
const SHORT: f64 = 200.0;
const TURNED: f64 = 0.05;
/// And with its palm straight up.
const UNDER: f64 = 3.0;

/// The most the hand turns what it lays off the straight way there, halfway (rad: 80 degrees); how
/// fast (rad/s); and how uneasy that is itself (a radian, squared).
const EASED: f64 = 1.4;
const EASING: f64 = 9.0;
const OFF: f64 = 0.5;

/// How far off the way from carried to laid (`at`, `gone` of it; a turn, rad) the hand turns, a
/// moment `dt` after it was `off`: as the arm has it easier. (Straight from the one to the other,
/// both easy, the wrist and forearm were at their limits halfway.)
pub(super) fn eased(at: &Reached, off: DVec3, gone: f64, dt: f64) -> DVec3 {
    let most = EASED * 2.0 * (gone * (1.0 - gone)).max(0.0).sqrt();
    let uneasy = |off: DVec3| {
        let rotation = DQuat::from_scaled_axis(off) * at.held.rotation;
        let held = Frame64::new(at.held.position, rotation.normalize());
        let (strain, swivel) = Reached { held, ..*at }.easiest(ELBOWS);
        let short = Reached { held, ..*at }.forearm(swivel).1;
        strain + SHORT * short + OFF * off.length_squared()
    };
    let off = off.clamp_length_max(most);
    // (Down the slope of it, as steep each way as it is.)
    let step = EASING * dt;
    let slope =
        DVec3::from_array(DVec3::AXES.map(|a| uneasy(off - a * step) - uneasy(off + a * step)));
    let to = (off + slope.clamp_length_max(1.0) * step).clamp_length_max(most);
    if uneasy(to) < uneasy(off) { to } else { off }
}

/// The arm as it `was`, its elbow swung out or in as far as the shoulder has to have it for the
/// hand to be `at` its hold: with a load in the hand the elbow gives way, not the hand. (A few
/// degrees behind, the hand came 11 cm off the scribe it was laying down.)
pub(super) fn giving(at: &Reached, mut was: Bent) -> Bent {
    let best = at.easiest(4 * ELBOWS).1;
    let way = best - was.swivel;
    was.swivel += [0.0, 0.25, 0.5, 0.75, 1.0]
        .map(|share| share * way)
        .into_iter()
        .find(|more| at.goes(was.swivel + more))
        .unwrap_or(0.0);
    was
}

/// How a tool is laid: turned so, its handle rolled so far in the hand (rad), and how far the hand
/// is short of it there (m).
#[derive(Clone, Copy, Debug)]
pub struct Lain {
    pub turn: DQuat,
    pub roll: f64,
    pub short: f64,
}

impl Animator {
    /// For what a body standing at `centre` (its up `up`) puts down ahead, `forward`: how it is to
    /// be turned, and how far its handle rolls in the hand (rad), for the arm to have it easiest.
    /// It can lie as any of `flats`, turned about `up`; the hand has it as `work` says for a turn.
    pub fn lays(
        &self,
        (centre, up, forward): (DVec3, DVec3, DVec3),
        flats: &[DQuat],
        work: &dyn Fn(DQuat) -> Work,
    ) -> Option<Lain> {
        let hand = &self.hands.as_ref()?.shapes()[0];
        let standing = Frame64::new(centre - up * heights().0, trunk_turn(up, forward, 0.0));
        let hips = standing.transform_point(bones::joints()[super::skeleton::BACK].2);
        // The easiest of `rolls` with it turned `round` from `flat`: how uneasy, the roll, how
        // far short of it the hand is.
        let easiest = |flat: DQuat, round: f64, rolls: [f64; 3]| {
            let held = work((DQuat::from_axis_angle(up, round) * flat).normalize());
            let rest = hand.rest(Hold::Grip(held.radius));
            let mut hold = Reached {
                side: 0,
                torso: &standing,
                rest,
                held: held.grip,
                up,
                forward,
            };
            let bend = bent_after(&hold, hips, 0.0);
            let leant = super::skeleton::then(&bend, &standing);
            hold.torso = &leant;
            // (The back of the hand down, its fingers are between the tool and the table.)
            let turn = held.grip.rotation * rest.rotation.inverse();
            let palm = (turn * DVec3::X).dot(up).max(0.0);
            let near = round.abs().min(TAU - round.abs());
            let settled = TURNED * near * near + UNDER * palm;
            (rolls.iter())
                .map(|roll| {
                    hold.held =
                        held.grip * Frame64::new(DVec3::ZERO, DQuat::from_rotation_y(*roll));
                    let (strain, swivel) = hold.easiest(ELBOWS);
                    let short = hold.forearm(swivel).1;
                    let cost = strain + SHORT * short + settled + 0.1 * roll * roll;
                    (cost, *roll, short)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap_or((f64::MAX, 0.0, 0.0))
        };
        let step = TAU / f64::from(WAYS);
        let (flat, mut round, mut best) = (flats.iter())
            .flat_map(|f| (0..WAYS).map(move |k| (*f, step * f64::from(k))))
            .map(|(flat, round)| (flat, round, easiest(flat, round, [-ROLL, 0.0, ROLL])))
            .min_by(|a, b| a.2.0.total_cmp(&b.2.0))?;
        let mut part = 1.0;
        for _ in 0..HALVED {
            part *= 0.5;
            let from = (round, best.1);
            for turned in [-1.0, 0.0, 1.0] {
                let to = from.0 + turned * part * step;
                let rolls = [-1.0, 0.0, 1.0].map(|r| (from.1 + r * part * ROLL).clamp(-ROLL, ROLL));
                let here = easiest(flat, to, rolls);
                if here.0 < best.0 {
                    (round, best) = (to, here);
                }
            }
        }
        Some(Lain {
            turn: (DQuat::from_axis_angle(up, round) * flat).normalize(),
            roll: best.1,
            short: best.2,
        })
    }
}

#[cfg(test)]
#[path = "laying_tests.rs"]
mod tests;
