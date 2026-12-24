//! Hands at work with a blade (ADR-0129): the right on the handle where the work view has the
//! tool, the left flat on what it cuts, holding it down. The arms go there and back in a moment;
//! the tool is drawn where the blade is, the hand on it.

use super::arms::{Bent, Reached};
use super::hands::Hold;
use super::holding::blend_arm;
use super::skeleton::{BACK, SHOULDER, then};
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

/// The places round a handle a hand tries: how many each way and how far apart (rad); how many
/// places of the elbow for each, and how fast it settles there (rad/s).
const SETTLES: (i32, f64) = (5, 0.22);
/// As many round one held as a pencil is.
const PINCHED: i32 = 2;
const TRIED: u32 = 8;
const SETTLING: f64 = 4.0;
/// How much easier another place has to be to go there.
const BETTER: f64 = 0.1;
/// How uneasy it is with the elbow over the hand (a metre).
const OVER: f64 = 12.0;

/// The most the trunk bends from the hips after what the arm alone does not reach (rad: 34
/// degrees to a side, 60 forward, as over a table), and the places tried.
const BENDS: f64 = 0.6;
const BOWS: f64 = 1.05;
const BENT_IN: u32 = 12;
/// How much nearer (m) it has to come for that, if it does not reach; and how fast it goes (rad/s).
const NEARER: f64 = 0.02;
const BENDING: f64 = 4.0;
/// So near the hips on the level (m) it is at the player's side, not before them.
const BESIDE: f64 = 0.4;

/// The bones that go with the trunk: itself, the head and both arms (`bones::SEGMENT_NAMES`).
const TRUNK: [usize; 8] = [1, 2, 3, 4, 5, 9, 10, 11];

/// How long the arms take to come to the work and to leave it (s): the hand opens and goes back,
/// it does not snap away.
const COMES: f64 = 0.25;
const LEAVES: f64 = 0.45;

/// Where hands work: the right's grip on a handle of a radius (m; `Hands::grip`'s frame), and
/// where the left lies, if it finds a place: the point, the surface's normal and the way its
/// fingers point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub grip: Frame64,
    pub radius: f64,
    /// If it is held as a pencil is: how far from the grip toward its working end (m).
    pub pinched: Option<f64>,
    /// If it lies slantwise in the fist, what it holds in line with it, as a knife does.
    pub slant: bool,
    /// How far round the handle the hand has it, from the tool's own way (rad).
    pub round: f64,
    /// Where the grip is going, and how far the body has gone with it (0 to 1).
    pub bound: Option<(Frame64, f64)>,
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
    /// How the hand had it, carried, in the trunk; and how the tool is turned in it by now.
    carried: Option<DQuat>,
    turned: Option<DQuat>,
    eased: DVec3,
    /// How the trunk is bent after it (about the hips).
    bows: DQuat,
    /// How far the left hand has come to the wood, and where it is.
    rested: f64,
    left: Option<Frame64>,
    bent: [Option<Bent>; 2],
    /// How far round the handle from where it was asked to the right hand has it (rad).
    settled: f64,
    /// Where it is easiest, as far as tried, and the place last tried.
    best: f64,
    tried: i32,
}

impl Work {
    /// How the right hand holds the handle.
    fn hold(&self) -> Hold {
        match self.pinched {
            Some(_) => Hold::Pinch(self.radius),
            None if self.slant => Hold::Slant(self.radius),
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

/// How far from the hips the trunk of `bones` bends over towards what its right hand holds (`at`,
/// the elbow `swivel` out) for the arm to reach it: the turn about the hips, none if it does.
pub(super) fn bent_after(at: &Reached, hips: DVec3, swivel: f64) -> Frame64 {
    let way = (at.held.position - hips).reject_from(at.up);
    let axis = at.up.cross(way).normalize_or(DVec3::X);
    let bent = |angle: f64| {
        let turn = DQuat::from_axis_angle(axis, angle);
        Frame64::new(hips - turn * hips, turn)
    };
    let reaches = |angle: f64| {
        let torso = then(&bent(angle), at.torso);
        let leaning = Reached {
            torso: &torso,
            ..*at
        };
        leaning.reaches(swivel)
    };
    if way.length() < BESIDE || reaches(0.0) {
        return Frame64::IDENTITY;
    }
    let ahead = way.normalize_or_zero().dot(at.forward).max(0.0);
    let most = BENDS + (BOWS - BENDS) * ahead;
    if !reaches(most) {
        // As near as it comes; and not at all for a little (it comes no nearer).
        let short = |angle: f64| {
            let torso = then(&bent(angle), at.torso);
            let leaning = Reached {
                torso: &torso,
                ..*at
            };
            leaning.forearm(swivel).1
        };
        let nearest = (1..=4)
            .map(|k| most * 0.25 * f64::from(k))
            .map(|angle| (short(angle), angle))
            .fold(
                (short(0.0) - NEARER, 0.0),
                |a, b| if b.0 < a.0 { b } else { a },
            );
        return bent(nearest.1);
    }
    let (mut lo, mut hi) = (0.0, most);
    for _ in 0..BENT_IN {
        let mid = 0.5 * (lo + hi);
        if reaches(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    bent(hi)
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

    /// How character `key`'s right hand holds a tool that it carries `carried`: at work, as that
    /// is done.
    pub fn grips(&self, key: u32, carried: Hold) -> Hold {
        (self.states.get(&key))
            .and_then(|s| s.working.at.filter(|_| s.working.came > 0.5))
            .filter(|w| w.pinched.is_some())
            .map_or(carried, |w| w.hold())
    }

    /// How what character `key`'s right hand has at `work` is turned: as the hand turns it, on its
    /// way down.
    pub fn turned(&self, key: u32, work: &Work) -> DQuat {
        let turned = self.states.get(&key).and_then(|s| s.working.turned);
        turned.unwrap_or(work.grip.rotation)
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
        w.came = (w.came + if w.on { step } else { -dt / LEAVES }).clamp(0.0, 1.0);
        let Some(mut work) = w.at.filter(|_| w.came > 0.0) else {
            self.working = Working::default();
            return bones;
        };
        let rest = self.hands[0].rest(work.hold());
        w.turned = work.bound.map(|(there, gone)| {
            // From how it is carried to how it is laid, both as an arm has it easy, the tool
            // staying in the fist. (Turned as its body hung, off the fist, the wrist was wrung
            // half round to it at the hip; the user, 2026-12-24: "twists his hand".)
            let hand = bones[5].rotation * rest.rotation;
            let from = *(w.carried).get_or_insert(bones[1].rotation.inverse() * hand);
            let roll = DQuat::from_rotation_y(work.round);
            let to = there.rotation.slerp(work.grip.rotation, gone) * roll;
            ((bones[1].rotation * from).slerp(to, gone) * roll.inverse()).normalize()
        });
        if let Some(turned) = w.turned {
            work.grip.rotation = turned;
        }
        if work.leans.is_none() {
            // (A saw at the end of its stroke, a thing set down far off: the hand stopped short.)
            let hips = bones[0].transform_point(bones::joints()[BACK].2);
            let at = Reached {
                side: 0,
                torso: &bones[1],
                rest,
                held: work.grip,
                up,
                forward,
            };
            let swivel = w.bent[0].map_or(0.0, |b| b.swivel);
            let mut to = bent_after(&at, hips, swivel).rotation;
            // The body goes over with the arm, not after it when it has run out.
            if let Some((held, share)) = work.bound {
                let there = bent_after(&Reached { held, ..at }, hips, swivel).rotation;
                let with = DQuat::IDENTITY.slerp(there, share);
                if with.w.abs() < to.w.abs() {
                    to = with;
                }
            }
            let off = w.bows.angle_between(to);
            w.bows = (w.bows)
                .slerp(to, (BENDING * dt / off.max(1e-9)).min(1.0))
                .normalize();
            let share = DQuat::IDENTITY.slerp(w.bows, smooth(w.came));
            let bend = Frame64::new(hips - share * hips, share);
            for k in TRUNK {
                bones[k] = then(&bend, &bones[k]);
            }
        }
        let torso = work.leans.map_or(bones[1], |(eyes, share)| {
            leant(bones[1], eyes, share, (up, forward))
        });
        if let Some((_, gone)) = work.bound {
            let turn = DQuat::from_rotation_y(work.round);
            let at = Reached {
                side: 0,
                torso: &torso,
                rest,
                held: work.grip * Frame64::new(DVec3::ZERO, turn),
                up,
                forward,
            };
            w.eased = super::laying::eased(&at, w.eased, gone, dt);
            work.grip.rotation =
                (DQuat::from_scaled_axis(w.eased) * work.grip.rotation).normalize();
            w.turned = Some(work.grip.rotation);
            let held = work.grip * Frame64::new(DVec3::ZERO, turn);
            w.bent[0] = w.bent[0].map(|was| super::laying::giving(&Reached { held, ..at }, was));
        }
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
        let held = |more: f64| {
            let turn = DQuat::from_rotation_y(work.round + more);
            work.grip * Frame64::new(DVec3::Y * work.pinched.unwrap_or(0.0), turn)
        };
        // (Close to a short tool the hand settles on its handle as the arm has it easiest.)
        if work.leans.is_none() {
            w.best = 0.0;
        } else {
            let uneasy = |more: f64| {
                let hold = Reached {
                    side: 0,
                    torso: &torso,
                    rest,
                    held: held(more),
                    up,
                    forward,
                };
                let (strain, swivel) = hold.easiest(TRIED);
                // (An elbow over the hand puts the sleeve before the eyes.)
                let ([elbow, wrist], _) = hold.forearm(swivel);
                let over = (elbow - wrist).dot(up).max(0.0);
                strain + 0.2 * more * more + OVER * over
            };
            // (Between fingertips it lies as it lies, the hand on its side on the wood.)
            let turns = work.pinched.map_or(SETTLES.0, |_| PINCHED);
            // (All at first, then one place round it a frame: they change slowly.)
            let first = w.bent[0].is_none();
            w.tried = (w.tried + 1) % (2 * turns + 1);
            let now = f64::from(w.tried - turns) * SETTLES.1;
            w.best = (-turns..=turns)
                .map(|k| f64::from(k) * SETTLES.1)
                .filter(|more| first || (more - now).abs() < 1e-9)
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
        w.settled += (w.best - w.settled).clamp(-most, most);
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
