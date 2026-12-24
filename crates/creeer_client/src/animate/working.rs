//! Hands at work with a blade (ADR-0129): the right on the handle where the work view has the
//! tool, the left flat on what it cuts, holding it down. The arms go there and back in a moment;
//! the tool is drawn where the blade is, the hand on it.

use super::arms::{Bent, Reached};
use super::hands::Hold;
use super::holding::blend_arm;
use super::skeleton::SHOULDER;
use super::wrist::within_range;
use super::{Animator, State};
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::character::bones;

/// Leaning in, the shoulders come along with the eyes: how far under them and behind them the
/// middle of the shoulders is (m), and how far the trunk is bent over (rad). (Lower the wrists
/// bend to their limit and the elbows are in the bench; higher the sleeves are before the eyes.)
const UNDER: f64 = 0.12;
const BEHIND: f64 = 0.19;
const BENT_OVER: f64 = 0.7;

/// The places round a handle a hand tries, and the slants of the handle across its palm: how many
/// each way and how far apart (rad); how many places of the elbow for each, and how fast it
/// settles there (rad/s).
const SETTLES: (i32, f64) = (5, 0.22);
const SLANTS: (i32, f64) = (2, 0.3);
/// As many round one held as a pencil is.
const PINCHED: i32 = 2;
const TRIED: u32 = 8;
const SETTLING: f64 = 4.0;
/// How much easier another place has to be to go there.
const BETTER: f64 = 0.1;
/// How uneasy it is with the elbow over the hand (a metre).
const OVER: f64 = 12.0;

/// How long the arms take to come to the work and to leave it (s).
const COMES: f64 = 0.25;

/// Where hands work: the right's grip on a handle of a radius (m; `Hands::grip`'s frame), and
/// where the left lies, if it finds a place: the point, the surface's normal and the way its
/// fingers point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub grip: Frame64,
    pub radius: f64,
    /// If it is held as a pencil is: how far from the grip toward its working end (m).
    pub pinched: Option<f64>,
    /// How far round the handle the hand has it, from the tool's own way (rad).
    pub round: f64,
    /// Where the eyes lean in to, and how far they have (0 to 1). Close by, the arms alone are
    /// drawn, from shoulders that have come along.
    pub leans: Option<(DVec3, f64)>,
    pub rests: Option<(DVec3, DVec3, DVec3)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Working {
    /// What it works at (still told: on), as the arms go there and back.
    at: Option<Work>,
    on: bool,
    came: f64,
    /// How far the left hand has come to the wood, and where it is.
    rested: f64,
    left: Option<Frame64>,
    bent: [Option<Bent>; 2],
    /// How far round the handle from where it was asked to the right hand has it, and how far
    /// slantwise the handle lies across its palm (rad).
    settled: (f64, f64),
    /// Where it is easiest, as far as tried, and the place last tried.
    best: (f64, f64),
    tried: i32,
}

impl Work {
    /// How the right hand holds the handle.
    fn hold(&self) -> Hold {
        match self.pinched {
            Some(_) => Hold::Pinch(self.radius),
            None => Hold::Grip(self.radius),
        }
    }

    /// Whether the eyes are down close to it.
    pub fn close(&self) -> bool {
        self.leans.is_some_and(|(_, share)| share > 0.5)
    }
}

/// `torso` as it is with the eyes leant over to `eyes`, a `share` of the way there.
fn leant(torso: Frame64, eyes: DVec3, share: f64, (up, forward): (DVec3, DVec3)) -> Frame64 {
    let joints = bones::joints();
    let middle = 0.5 * (joints[SHOULDER[0]].2 + joints[SHOULDER[1]].2);
    let over = DQuat::from_axis_angle(up.cross(forward).normalize_or(DVec3::X), BENT_OVER);
    let turn = (over * torso.rotation).normalize();
    let to = eyes - up * UNDER - forward * BEHIND - turn * middle;
    Frame64::new(
        torso.position.lerp(to, share),
        torso.rotation.slerp(turn, share).normalize(),
    )
}

fn smooth(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}

impl Animator {
    /// What character `key`'s hands work at this frame, if anything.
    pub fn works(&mut self, key: u32, work: Option<Work>) {
        if let Some(state) = self.states.get_mut(&key) {
            state.working.on = work.is_some();
            state.working.at = work.or(state.working.at);
        }
    }

    /// How character `key`'s right hand holds a tool's handle of `radius` (m): at work, as that
    /// is done.
    pub fn grips(&self, key: u32, radius: f64) -> Hold {
        (self.states.get(&key))
            .and_then(|s| s.working.at.filter(|_| s.working.came > 0.5))
            .filter(|w| w.pinched.is_some())
            .map_or(Hold::Grip(radius), |w| w.hold())
    }

    /// How far its arms have come to that work (0 to 1).
    pub fn at_work(&self, key: u32) -> f64 {
        (self.states.get(&key)).map_or(0.0, |s| smooth(s.working.came))
    }
}

impl State {
    pub(super) fn work_out(
        &mut self,
        mut bones: Vec<Frame64>,
        (up, forward): (DVec3, DVec3),
        dt: f64,
    ) -> Vec<Frame64> {
        let step = dt / COMES;
        let w = &mut self.working;
        w.came = (w.came + if w.on { step } else { -step }).clamp(0.0, 1.0);
        let Some(work) = w.at.filter(|_| w.came > 0.0) else {
            self.working = Working::default();
            return bones;
        };
        let torso = work.leans.map_or(bones[1], |(eyes, share)| {
            leant(bones[1], eyes, share, (up, forward))
        });
        let reach = |side: usize, rest: Frame64, held: Frame64, was: Option<Bent>| {
            Reached {
                side,
                torso: &torso,
                rest,
                held,
                up,
                forward,
            }
            .arm(was, dt)
        };
        let rest = self.hands[0].rest(work.hold());
        let held = |(more, slant): (f64, f64)| {
            let turn = DQuat::from_rotation_y(work.round + more) * DQuat::from_rotation_x(slant);
            work.grip * Frame64::new(DVec3::Y * work.pinched.unwrap_or(0.0), turn)
        };
        // (Close to a short tool the hand settles on its handle as the arm has it easiest.)
        if work.leans.is_none() {
            w.best = (0.0, 0.0);
        } else {
            let uneasy = |(more, slant): (f64, f64)| {
                let hold = Reached {
                    side: 0,
                    torso: &torso,
                    rest,
                    held: held((more, slant)),
                    up,
                    forward,
                };
                let (strain, swivel) = hold.easiest(TRIED);
                // (An elbow over the hand puts the sleeve before the eyes.)
                let ([elbow, wrist], _) = hold.forearm(swivel);
                let over = (elbow - wrist).dot(up).max(0.0);
                strain + 0.2 * more * more + 0.8 * slant * slant + OVER * over
            };
            // (Between fingertips it lies as it lies, the hand on its side on the wood.)
            let (turns, slants) = match work.pinched {
                Some(_) => (PINCHED, 0),
                None => (SETTLES.0, SLANTS.0),
            };
            let places = |n: i32, apart: f64| (-n..=n).map(move |k| f64::from(k) * apart);
            // (All at first, then one place round it a frame: they change slowly.)
            let first = w.bent[0].is_none();
            w.tried = (w.tried + 1) % (2 * turns + 1);
            let now = f64::from(w.tried - turns) * SETTLES.1;
            w.best = places(turns, SETTLES.1)
                .filter(|more| first || (more - now).abs() < 1e-9)
                .flat_map(|more| places(slants, SLANTS.1).map(move |slant| (more, slant)))
                .map(|at| (uneasy(at), at))
                .fold((uneasy(w.best), w.best), |a, b| {
                    if b.0 < a.0 - BETTER { b } else { a }
                })
                .1;
        }
        let most = if w.bent[0].is_some() {
            SETTLING * dt
        } else {
            f64::MAX
        };
        w.settled.0 += (w.best.0 - w.settled.0).clamp(-most, most);
        w.settled.1 += (w.best.1 - w.settled.1).clamp(-most, most);
        let arm = reach(0, rest, held(w.settled), w.bent[0]);
        w.bent[0] = Some(arm.at);
        blend_arm(&mut bones, 0, &arm.bones, smooth(w.came));
        if work.leans.is_some() {
            within_range(&mut bones, 0, rest);
        }
        // The left, flat on the wood, sliding along with the work.
        let lies = work.rests.map(|(at, normal, fingers)| {
            let z = fingers.reject_from(normal).normalize_or(forward);
            let x = normal * -self.hands[1].palm_sign();
            let turn = DQuat::from_mat3(&DMat3::from_cols(x, z.cross(x), z));
            Frame64::new(at, turn)
        });
        let on = w.on && lies.is_some();
        w.rested = (w.rested + if on { step } else { -step }).clamp(0.0, 1.0);
        if let Some(to) = lies {
            let share = (8.0 * dt).min(1.0);
            w.left = Some(w.left.map_or(to, |from| {
                Frame64::new(
                    from.position.lerp(to.position, share),
                    from.rotation.slerp(to.rotation, share).normalize(),
                )
            }));
        }
        if let Some(left) = w.left.filter(|_| w.rested > 0.0) {
            let arm = reach(1, self.hands[1].rest(Hold::Open), left, w.bent[1]);
            w.bent[1] = Some(arm.at);
            blend_arm(&mut bones, 1, &arm.bones, smooth(w.rested));
            if w.rested > 0.5 {
                self.holds[1] = Hold::Open;
            }
        }
        bones
    }
}
