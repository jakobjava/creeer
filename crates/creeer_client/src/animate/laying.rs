//! How a hand lays a tool down (ADR-0139): turned the way on the table that the arm has it
//! easiest. (Laid as it happened to hang, the wrist was bent a quarter turn to it and the hand
//! came to rest beside the handle; the user, 2026-12-24: "twists his hand and dislocates a
//! shoulder". People choose the grip and the turn for how the hand ends up: Rosenbaum et al.
//! 1990, "end-state comfort".)

use super::arms::{Bent, Reached, SWINGING, SWIVEL, TRIED};
use super::skeleton::trunk_turn;
use super::trunk::{bent_after, twisted};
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
/// And with its palm straight up; so far up its fingers are under what it holds.
const UNDER: f64 = 3.0;
const PALM: f64 = 0.3;

/// The most the hand turns what it lays off the straight way there, halfway (rad: 80 degrees); how
/// fast (rad/s); and how uneasy that is itself (a radian, squared).
const EASED: f64 = 1.4;
const EASING: f64 = 14.0;
const OFF: f64 = 0.5;
/// Giving way, the elbow goes to the nearest place either way that the shoulder has, looked for so
/// far apart (rad), and so many.
const GIVES: (u32, f64) = (24, 0.06);
/// How uneasy it is to go over to another place for it, a radian off (squared). (Two as easy, over
/// and under the hand, it went to and fro between them from frame to frame, till it stood where
/// there was no way on: the hand 20 cm off.)
const STAYS: f64 = 0.6;
/// It is swung for where the hand will be so soon (s), at a hand's pace at most (m/s).
const LOOKS: f64 = 0.15;
const PACE: f64 = 2.2;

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

/// The elbow's place for the hand to be `at` its hold, a moment `dt` after the arm was as it `was`:
/// on its way to where it is easiest now and a moment on, and there as soon as the shoulder has to
/// have it; with a load in the hand the elbow gives way, not the hand. (A few degrees behind, the
/// hand came 11 cm off the scribe it was laying down; and chosen for now alone, it stood behind the
/// trunk when the hand had come up beside it and there was no way through between: 7 cm.)
pub(super) fn giving(at: &Reached, was: Bent, dt: f64) -> f64 {
    let went = at.held.position - at.torso.transform_point(was.held);
    let on = went.clamp_length_max(1.5 * PACE * dt) * (LOOKS / dt.max(1e-3));
    let held = Frame64::new(at.held.position + on, at.held.rotation);
    let ahead = Reached { held, ..*at };
    let best = (0..TRIED)
        .map(|k| SWIVEL.0 + (SWIVEL.1 - SWIVEL.0) * f64::from(k) / f64::from(TRIED - 1))
        .map(|s| {
            let over = s - was.swivel;
            (at.uneasy(s) + ahead.uneasy(s) + STAYS * over * over, s)
        })
        .fold((f64::MAX, was.swivel), |a, b| if b.0 < a.0 { b } else { a })
        .1;
    let way = best - was.swivel;
    let swings = way.clamp(-SWINGING * dt, SWINGING * dt);
    // (By no more than it has to: far at once, over to the other side of the hand, the whole arm was
    // late, and the hand with it.)
    let on = if way < 0.0 { -GIVES.1 } else { GIVES.1 };
    (0..=2 * GIVES.0)
        .map(|k| f64::from(k.div_ceil(2)) * if k % 2 == 1 { on } else { -on })
        .map(|off| was.swivel + swings + off)
        .filter(|s| (SWIVEL.0..=SWIVEL.1).contains(s))
        .find(|s| at.goes(*s))
        .unwrap_or(was.swivel + swings)
}

/// How a tool is laid: turned so, its handle rolled so far in the hand (rad), and how far the hand
/// is short of it there (m).
#[derive(Clone, Copy, Debug)]
pub struct Lain {
    pub turn: DQuat,
    pub roll: f64,
    pub short: f64,
    /// How far the trunk turns with it (rad about up).
    pub twist: f64,
    /// Whether an arm has it so with no joint past its range; and how uneasy it is.
    pub able: bool,
    pub uneasy: f64,
}

/// Turned as the player wants it, the handle rolls in the fingers by such steps, so many either
/// way.
const ROLLS: (i32, f64) = (4, TAU / 24.0);
/// Taken by another place, it comes to that any way round.
const ANY: (i32, f64) = (6, TAU / 12.0);
/// And the trunk turns by so much either way (rad: up to 45 degrees, as a person's goes), and how
/// uneasy that is (a radian, squared).
const TWISTS: [f64; 4] = [-0.3, 0.3, -0.78, 0.78];
const SIDEWAYS: f64 = 0.55;
const TWISTED: f64 = 2.0;
/// And with a joint past its range; and with the hand farther than so much (m) short of it, which is
/// worse. (Else an easy arm 9 cm beside the saw was better than a strained one on it.)
const PAST: f64 = 50.0;
const OFF_IT: (f64, f64) = (0.02, 100.0);

/// Round a handle that lies as it does, the hand tries so many ways; and how uneasy a turn of it in
/// the fingers is once it is carried (rad, squared).
const ROUND: i32 = 24;
const REGRIPS: f64 = 0.12;

impl Animator {
    /// How far round the handle of a tool that lies as `work` says (rad) the right hand of a body
    /// standing at `centre` comes to it easiest, of `rolls` (none: all round), and how far short
    /// of it the hand is then (m).
    pub fn takes(
        &self,
        (centre, up, forward): (DVec3, DVec3, DVec3),
        work: &Work,
        only: Option<f64>,
    ) -> (f64, f64) {
        let Some(hands) = &self.hands else {
            return (0.0, 0.0);
        };
        let rest = hands.shapes()[0].rest(work.hold());
        let standing = Frame64::new(centre - up * heights().0, trunk_turn(up, forward, 0.0));
        let hips = standing.transform_point(bones::joints()[super::skeleton::BACK].2);
        let uneasy = |roll: f64| {
            let held = work.grip * Frame64::new(DVec3::ZERO, DQuat::from_rotation_y(roll));
            let mut hold = Reached {
                side: 0,
                torso: &standing,
                rest,
                held,
                up,
                forward,
            };
            let leant = super::skeleton::then(&bent_after(&hold, hips, 0.0), &standing);
            hold.torso = &leant;
            let (strain, swivel) = hold.easiest(ELBOWS);
            // (The back of the hand down, its fingers would be under what the tool lies on.)
            let palm = ((held.rotation * rest.rotation.inverse()) * DVec3::X)
                .dot(up)
                .max(0.0);
            let short = hold.forearm(swivel).1;
            let cost = strain + SHORT * short + UNDER * palm + REGRIPS * roll * roll;
            (cost, roll, short)
        };
        let all = -ROUND / 2..ROUND / 2;
        let best = only.map(uneasy).or_else(|| {
            all.map(|k| uneasy(f64::from(k) * TAU / f64::from(ROUND)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        });
        best.map_or((0.0, 0.0), |b| (b.1, b.2))
    }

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
            let rest = hand.rest(held.hold());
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
            twist: 0.0,
            able: true,
            uneasy: best.0,
        })
    }

    /// How far short of what it has as `held` says the hand is, at most bent over after it (m).
    pub fn lacks(&self, (centre, up, forward): (DVec3, DVec3, DVec3), held: &Work) -> f64 {
        let Some(hands) = &self.hands else {
            return 0.0;
        };
        let standing = Frame64::new(centre - up * heights().0, trunk_turn(up, forward, 0.0));
        let hips = standing.transform_point(bones::joints()[super::skeleton::BACK].2);
        let torso = super::skeleton::then(&twisted(held.twist, (hips, up)), &standing);
        let mut hold = Reached {
            side: 0,
            torso: &torso,
            rest: hands.shapes()[0].rest(held.hold()),
            held: held.grip * Frame64::new(DVec3::ZERO, DQuat::from_rotation_y(held.round)),
            up,
            forward,
        };
        let leant = super::skeleton::then(&bent_after(&hold, hips, 0.0), &torso);
        hold.torso = &leant;
        hold.forearm(hold.easiest(ELBOWS).1).1
    }

    /// As [`Self::lays`], for what the player has turned so themself: the hand has it as `held`
    /// says, its handle rolled `was` by now; or, none, the hand has yet to come to it there.
    pub fn lays_so(
        &self,
        (centre, up, forward): (DVec3, DVec3, DVec3),
        (turn, held): (DQuat, &Work),
        was: Option<f64>,
    ) -> Option<Lain> {
        let rest = self.hands.as_ref()?.shapes()[0].rest(held.hold());
        let standing = Frame64::new(centre - up * heights().0, trunk_turn(up, forward, 0.0));
        let hips = standing.transform_point(bones::joints()[super::skeleton::BACK].2);
        let of = |twist: f64, roll: f64| {
            let torso = super::skeleton::then(&twisted(twist, (hips, up)), &standing);
            let mut hold = Reached {
                side: 0,
                torso: &torso,
                rest,
                held: held.grip * Frame64::new(DVec3::ZERO, DQuat::from_rotation_y(roll)),
                up,
                forward,
            };
            let leant = super::skeleton::then(&bent_after(&hold, hips, 0.0), &torso);
            hold.torso = &leant;
            let palm = (hold.held.rotation * rest.rotation.inverse()) * DVec3::X;
            let palm = palm.dot(up).max(0.0);
            let (strain, swivel) = hold.easiest(ELBOWS);
            let short = hold.forearm(swivel).1;
            let off = was.map_or(0.0, |was| roll - was);
            let settled = UNDER * palm + REGRIPS * off * off + TWISTED * twist * twist;
            let able = palm < PALM && hold.able(swivel);
            let past = if able { 0.0 } else { PAST };
            let past = past + if short < OFF_IT.0 { 0.0 } else { OFF_IT.1 };
            let cost = strain + SHORT * short + settled + past;
            let lain = Lain {
                turn,
                roll,
                short,
                twist,
                able,
                uneasy: cost,
            };
            (cost, lain)
        };
        let (rolls, step) = if was.is_some() { ROLLS } else { ANY };
        let best = (-rolls..=rolls)
            .map(|k| was.unwrap_or(0.0) + f64::from(k) * step)
            .flat_map(|roll| [0.0, -SIDEWAYS, SIDEWAYS].map(|twist| of(twist, roll)))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        // (And then the trunk turned as is best for that.)
        (TWISTS.map(|twist| of(twist, best.1.roll)).into_iter())
            .chain([best])
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|b| b.1)
    }
}

#[cfg(test)]
#[path = "laying_tests.rs"]
mod tests;
