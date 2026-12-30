//! Hands at work with a blade (ADR-0129): the right on the handle where the work view has the
//! tool, the left flat on what it cuts, holding it down. The arms go there and back in a moment;
//! the tool is drawn where the blade is, the hand on it.

use super::arms::{Bent, Reached};
use super::hands::Hold;
use super::holding::blend_arm;
use super::resting::{Resting, led};
use super::skeleton::{BACK, SHOULDER, then};
use super::trunk::{bent_after, leant, shoulder_back, twisted};
use super::wrist::within_range;
use super::{Animator, State};
use creeer_math::glam::{DQuat, DVec3};
use creeer_math::{Frame64, det};
use creeer_sim::character::bones;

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

/// How fast the trunk bends after what the arm does not reach (rad/s).
const BENDING: f64 = 4.0;
/// How soon it turns a shoulder back (1/s).
const FACES: f64 = 6.0;

/// The bones that go with the trunk: itself, the head and both arms (`bones::SEGMENT_NAMES`).
const TRUNK: [usize; 8] = [1, 2, 3, 4, 5, 9, 10, 11];

/// How long the arms take to come to the work and to leave it (s): the hand opens and goes back,
/// it does not snap away.
const COMES: f64 = 0.25;
const LEAVES: f64 = 0.45;
/// What is put down from the side sets out from where the hand hangs, till so far on its way.
const SETS_OUT: f64 = 0.05;
/// On its way to a handle the hand goes past a point over it and nearer (m), its fingers this
/// much wider than it (m, from its middle).
const PAST: (f64, f64) = (0.25, 0.10);
const OPENS: f64 = 0.018;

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
    /// How far the trunk turns with it by when it lies there (rad about up).
    pub twist: f64,
    /// Where the grip is going, and how far the body has gone with it (0 to 1).
    pub bound: Option<(Frame64, f64)>,
    /// While the hand is on its way to it from hanging: how far (0 to 1, of the time).
    pub comes: Option<f64>,
    /// Brought to the side: the end of its way there, and how far on that it is brought to where the
    /// hand just hangs instead (0 to 1).
    pub hangs: Option<(DVec3, f64)>,
    /// How far the body goes down for it by when it is there (m).
    pub down: f64,
    /// Where the hand has it, if not by its handle: how far off that and turned how from it (the
    /// thing's frame); and while it goes there from another place, it at rest: the hand's place
    /// there, and how far it has gone (0 to 1, of the time).
    pub taken: Option<(DVec3, DQuat)>,
    pub shifts: Option<(Frame64, f64)>,
    /// Where the eyes lean in to, and how far they have (0 to 1). Close by, the arms alone are
    /// drawn, from shoulders that have come along.
    pub leans: Option<(DVec3, f64)>,
    pub rests: Option<(DVec3, DVec3, DVec3)>,
    /// If it holds nothing but lies flat there, its knuckles at the grip: the surface's normal
    /// and the way its fingers point.
    pub flat: Option<(DVec3, DVec3)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Working {
    /// What it works at (still told: on), as the arms go there and back.
    pub(super) at: Option<Work>,
    pub(super) on: bool,
    pub(super) came: f64,
    /// How the hand had it, carried, in the trunk; and how the tool is turned in it by now.
    carried: Option<DQuat>,
    turned: Option<DQuat>,
    /// How far on its way it was; so much less, it goes another way.
    gone: f64,
    brought: Option<DVec3>,
    eased: DVec3,
    /// How the trunk is bent after it (about the hips).
    bows: DQuat,
    /// How far it has turned its shoulder back (rad).
    faced: f64,
    pub(super) resting: Resting,
    bent: Option<Bent>,
    /// How far round the handle from where it was asked to the right hand has it (rad).
    settled: f64,
    /// Where it is easiest, as far as tried, and the place last tried.
    best: f64,
    tried: i32,
}

/// See [`Working::gone`].
const AGAIN: f64 = 0.5;

impl Work {
    /// How the right hand holds the handle.
    pub(super) fn hold(&self) -> Hold {
        match self.pinched {
            _ if self.flat.is_some() => Hold::Open,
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

/// Where the hand is, `gone` of its way from where it hangs to a handle that lies `there`: up and
/// ahead, and down on it from above.
fn coming(hangs: DVec3, there: DVec3, gone: f64, (up, forward): (DVec3, DVec3)) -> DVec3 {
    let past = there + up * PAST.0 - forward * PAST.1;
    let (a, b) = (hangs.lerp(past, gone), past.lerp(there, gone));
    a.lerp(b, gone)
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
            .and_then(|w| w.holds_anew())
            .unwrap_or(carried)
    }

    /// Where the handle is of what character `key`'s right hand has at `work`, and how turned: as
    /// the hand turns it, on its way down, and brings it to its side.
    pub fn turned(&self, key: u32, work: &Work) -> Frame64 {
        if work.shifts.is_some() {
            return work.own_handle(work.grip);
        }
        let has = self.states.get(&key).map(|s| &s.working);
        let brought = has.and_then(|w| w.brought.filter(|_| work.bound.is_some()));
        work.own_handle(Frame64::new(
            brought.unwrap_or(work.grip.position),
            has.and_then(|w| w.turned).unwrap_or(work.grip.rotation),
        ))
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
        if let Some((normal, fingers)) = work.flat {
            work.grip = self.hands[0].flat_on(work.grip.position, normal, fingers);
            if w.came > 0.5 {
                self.holds[0] = Hold::Open;
            }
        }
        let rest = self.hands[0].rest(work.hold());
        let hangs = (bones[5] * rest).position;
        if work.bound.is_some() {
            // No farther from the shoulder than the hand hangs, at either end of its way: what it has
            // is that far off its place, and an arm that hangs is straight. (Brought to the side the
            // hand came 5 to 8 cm short; set out from there the arm ran out, and was 3 cm behind;
            // measured 2026-12-30. Straight to where it hangs, it went at 3.4 m/s.)
            let gone = work.bound.map_or(1.0, |b| b.1);
            let (off, share) = match work.hangs {
                Some((end, share)) => (hangs - end, smooth(share)),
                None if work.comes.is_none() => (DVec3::ZERO, (1.0 - gone / SETS_OUT).max(0.0)),
                None => (DVec3::ZERO, 0.0),
            };
            let shoulder = bones[1].transform_point(bones::joints()[SHOULDER[0]].2);
            let at = work.grip.position + off * share - shoulder;
            let near = at.clamp_length_max((hangs - shoulder).length());
            work.grip.position = shoulder + at.lerp(near, share);
            w.brought = Some(work.grip.position);
        }
        if let (Some(t), Some((there, _))) = (work.comes, work.bound) {
            work.grip.position = coming(hangs, there.position, led(t), (up, forward));
            work.bound = Some((there, led(t)));
            // (The fingers open round the handle until the hand has it.)
            let open = OPENS * (1.0 - smooth(((t - 0.6) / 0.35).clamp(0.0, 1.0)));
            self.holds[0] = Hold::Grip(work.radius + open * smooth((4.0 * t).min(1.0)));
        }
        // (By another place than it is carried by, it is there already, and is so turned.)
        let anew = work.taken.is_some() || work.shifts.is_some();
        work.grip = work.shifted(up);
        w.turned = work.bound.map(|(there, gone)| {
            if anew {
                (w.carried, w.gone) = (None, gone);
                return work.grip.rotation;
            }
            // From how it is carried to how it is laid, both as an arm has it easy, the tool
            // staying in the fist. (Turned as its body hung, off the fist, the wrist was wrung
            // half round to it at the hip; the user, 2026-12-24: "twists his hand".)
            let hand = bones[5].rotation * rest.rotation;
            let roll = DQuat::from_rotation_y(work.round);
            // (Swung round to lie another way, it goes on from how the hand has it.)
            let hand = match w.turned.filter(|_| gone < w.gone - AGAIN) {
                Some(turned) => {
                    w.carried = None;
                    turned * roll
                }
                None => hand,
            };
            w.gone = gone;
            let from = *(w.carried).get_or_insert(bones[1].rotation.inverse() * hand);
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
            let swivel = w.bent.map_or(0.0, |b| b.swivel);
            let turned = |share: f64| twisted(work.twist * share, (hips, up));
            // (As it is rolled in the hand: without, the trunk was bent for another wrist than the
            // hand had been chosen by, and that stopped 5 cm short.)
            let round = work.round + w.settled;
            let rolls = Frame64::new(DVec3::ZERO, DQuat::from_rotation_y(round));
            let bent = |held: Frame64, share: f64| {
                let (held, twist) = (held * rolls, turned(share));
                let torso = &then(&twist, &bones[1]);
                let at = Reached { torso, held, ..at };
                bent_after(&at, hips, swivel).rotation * twist.rotation
            };
            let mut to = bent(work.grip, work.bound.map_or(0.0, |b| b.1));
            // The body goes over with the arm, not after it when it has run out.
            if let Some((held, share)) = work.bound {
                let there = bent(held, 1.0);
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
        let torso = work.leans.map_or(bones[1], |leans| {
            let round = shoulder_back(&work, (up, forward));
            w.faced += (round - w.faced) * (1.0 - det::exp(-FACES * dt));
            leant(bones[1], leans, w.faced, (up, forward))
        });
        let mut gives = None;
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
            let eased = super::laying::eased(&at, w.eased, gone, dt);
            w.eased = if anew { DVec3::ZERO } else { eased };
            work.grip.rotation =
                (DQuat::from_scaled_axis(w.eased) * work.grip.rotation).normalize();
            w.turned = Some(work.grip.rotation);
            let held = work.grip * Frame64::new(DVec3::ZERO, turn);
            gives = (w.bent).map(|was| super::laying::giving(&Reached { held, ..at }, was, dt));
        }
        let reach = |held: Frame64, was: Option<Bent>| {
            let at = Reached {
                side: 0,
                torso: &torso,
                rest,
                held,
                up,
                forward,
            };
            gives.map_or_else(|| at.arm(was, dt), |swivel| at.with_elbow(swivel, was, dt))
        };
        let held = |more: f64| {
            let turn = DQuat::from_rotation_y(work.round + more);
            work.grip * Frame64::new(DVec3::Y * work.pinched.unwrap_or(0.0), turn)
        };
        // (At work the hand settles round the handle as the arm has it easiest. Filing at a vice it did
        // not: the wrist was held at the end of its range for as long as that went on; measured
        // 2026-12-30.)
        if anew || work.bound.is_some() {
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
            let turns = match work.pinched {
                _ if work.flat.is_some() => 0,
                Some(_) => PINCHED,
                None => SETTLES.0,
            };
            // (All at first, then one place round it a frame: they change slowly.)
            let first = w.bent.is_none();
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
        let most = if w.bent.is_some() {
            SETTLING * dt
        } else {
            f64::MAX
        };
        w.settled += (w.best - w.settled).clamp(-most, most);
        let arm = reach(held(w.settled), w.bent);
        w.bent = Some(arm.at);
        blend_arm(&mut bones, 0, &arm.bones, smooth(w.came));
        if work.leans.is_some() || work.bound.is_some() {
            within_range(&mut bones, 0, rest);
        }
        if work.bound.is_some() && w.came >= 1.0 {
            let round = DQuat::from_rotation_y(-work.round - w.settled);
            w.turned = Some((bones[5].rotation * rest.rotation * round).normalize());
        }
        let rests = work.rests.filter(|_| w.on);
        let leant = work.leans.map(|(_, share)| share);
        self.rest_left(&mut bones, &torso, (rests, leant), (up, forward, dt));
        bones
    }
}
