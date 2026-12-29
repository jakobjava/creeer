//! Holding a load as drawn (G2.10, ADR-0036): standing, the body turns to face what it holds;
//! it stoops and squats to it when it is held low, as the server's hands assume
//! (`reach::stooped`: the shoulders down by up to 0.7 m and on by 0.35 m), the trunk leaning at
//! the hips and the waist and the hips lowered (the legs' inverse kinematics keep the feet on
//! the ground); and the arms reach where the hands hold it (`grasp.rs`, `arms.rs`), coming to it
//! as a hand takes hold and going back from it as it lets go.

use super::State;
use super::arms::{Reached, arm_reach};
use super::feet::Ground;
use super::grasp::{Load, Reach, Reaching, Shape, slide};
use super::hands::Hold;
use super::skeleton::{self, ELBOW, SHOULDER, about, then, trunk_turn};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::{self, bones};
use creeer_sim::reach;

/// How long the arms take to reach out to a load and back from it (s): the hands from hanging
/// to before the body (about 0.4 m) along a smooth step, at most 1.7 m/s (peak hand speeds in
/// reaching 1.5–2 m/s).
pub(super) const REACHING: f64 = 0.35;
/// How far above the ground a hand under a load must be (m), and how far to go back under it.
const CLEAR: f64 = 0.03;
const LIFTED: f64 = 0.12;
/// An arm this uneasy (`Arm::strain`: about 1 with a joint at its range) or this short of where
/// it holds (m, counted as 1) takes a better hold, if it stays so this long (s); and not again
/// for so long after (s).
const UNEASY: f64 = 2.5;
const SHORT_IS: f64 = 0.05;
const FOR: f64 = 0.3;
/// So does a hand whose load has been turned this far since it took hold (rad), once it is no
/// longer being turned faster than this (rad/s): a stick picked up lying, carried aslant.
const TURNED: f64 = 0.3;
const TURNING: f64 = 0.6;
const AGAIN: f64 = 0.5;
/// How fast the hands slide to a new hold on what they hold (m/s, rad/s), in its own
/// frame (it moves with the load at once): a person's reaching speed, as [`REACHING`].
const SLIDE: f64 = 1.7;
const SLIDE_TURN: f64 = 12.0;
/// How fast the body stoops and straightens (1/s): critically damped, in about a third of a
/// second.
const STOOPING: f64 = 12.0;
/// The share of a stoop's lean bent at the waist (the rest at the hips: a back kept fairly
/// straight, as most lifts are), the most it leans (rad: 50°), and the share of it the head
/// looks down by.
pub(super) const BACK_SHARE: f64 = 0.3;
const MOST_STOOP: f64 = 0.87;
/// The most it leans crouched all the way down, to what the hands still come short of (rad:
/// 72°, the chest near the thighs): a stone on the ground before the feet.
pub(super) const CROUCHED: f64 = 1.25;
const LOOK_DOWN: f64 = 0.5;
/// What is this far above the feet is leant to, the hips coming down no further than this (m).
const STANDS: f64 = 0.7;
pub(super) const EASED: f64 = 0.06;
/// How near the hips come to the ankles squatting, beyond the legs' shortest (m).
const SQUAT_SPARE: f64 = 0.03;
/// The share of an arm's full reach it holds at easily (the elbow still bent, about 50°): held
/// farther below, the body stoops.
pub(super) const EASY: f64 = 0.9;

/// How far down the hips go at most, the legs folded under them (m).
pub(super) fn deepest() -> f64 {
    hip_height() - skeleton::shortest_leg() - SQUAT_SPARE
}

impl State {
    /// The stoop to what is held low this frame (`turns` given their bend at the waist and the
    /// head's look down): the lean at the hips (rad) and how far the hips go down and back (m).
    pub(super) fn stoop(
        &mut self,
        turns: &mut [DQuat; 14],
        up: DVec3,
        forward: DVec3,
        dt: f64,
    ) -> (f64, f64, f64) {
        let (lean, drop) = match self.held.as_ref().filter(|_| self.holding) {
            Some(load) => {
                let at = std::array::from_fn(|side| match self.grasps[side] {
                    Some(g) => Some(((load.frame * g.frame).position, g.hold)),
                    None => (side == 0).then(|| (load.held(), Hold::Grip(0.0))),
                });
                self.stoop_needed(load.held(), at, up, forward)
            }
            None => (0.0, 0.0),
        };
        let to = self.stoop_to_steady(up, forward);
        let (lean, drop) = (lean.max(to[0]), drop.max(to[1]).max(self.working.sinks()));
        // Each followed critically damped, stepped exactly (as `hips.rs`).
        for (k, want) in [lean, drop, to[2], to[3]].into_iter().enumerate() {
            let (e, v) = (self.stoop[2 * k] - want, self.stoop[2 * k + 1]);
            let (c, decay) = (v + STOOPING * e, creeer_math::det::exp(-STOOPING * dt));
            self.stoop[2 * k] = want + (e + c * dt) * decay;
            self.stoop[2 * k + 1] = (v - STOOPING * c * dt) * decay;
        }
        let lean = self.stoop[0].max(0.0);
        turns[0] = DQuat::from_rotation_x(BACK_SHARE * lean) * turns[0];
        turns[1] = DQuat::from_rotation_x(-(1.0 - LOOK_DOWN) * lean) * turns[1];
        self.turn_to_steady(turns, self.stoop[6]);
        (
            (1.0 - BACK_SHARE) * lean,
            self.stoop[2].max(0.0),
            self.stoop[4],
        )
    }

    /// How far the body stoops to what is `held` there (its lean, rad, and the hips' drop, m): along the way
    /// the server's hands assume the shoulders come down and on to what is held below them
    /// (`reach::stooped`), only as far as brings each hand's hold within [`EASY`] of its arm's
    /// reach, and at most all the way. (All the way at once, the body stooped to hold anything
    /// below its shoulders, a box at its elbows too.)
    pub(super) fn stoop_needed(
        &self,
        held: DVec3,
        hands: [Option<(DVec3, Hold)>; 2],
        up: DVec3,
        forward: DVec3,
    ) -> (f64, f64) {
        // Each hand's hold as last placed (at first, the point held) and the shoulders drawn
        // standing (the model's frame: x its left, y up, z the way it faces).
        let joints = bones::joints();
        let left = up.cross(forward).normalize_or(DVec3::X);
        let feet = self.centre - up * (character::heights().0 + self.drop);
        let reaches: [Option<(DVec3, DVec3, f64)>; 2] = std::array::from_fn(|side| {
            let (at, hold) = hands[side]?;
            let s = joints[SHOULDER[side]].2;
            let shoulder = feet + left * s.x + up * s.y + forward * s.z;
            Some((
                at,
                shoulder,
                EASY * arm_reach(side, self.hands[side].rest(hold)),
            ))
        });
        let short_of = |moved: DVec3| {
            (reaches.iter().flatten())
                .map(|(at, shoulder, easy)| (*at - *shoulder - moved).length() - easy)
                .fold(f64::MIN, f64::max)
        };
        // Held within easy reach standing (as most things are carried): no stoop.
        let standing_short = short_of(DVec3::ZERO);
        if standing_short <= 0.0 {
            return (0.0, 0.0);
        }
        let standing = reach::shoulders(self.centre, up);
        // Never squat or stoop for something held at or near chest/shoulder height (e.g. held far
        // out ahead): stooping only helps reach loads genuinely below the upper torso.
        if (standing - held).dot(up) < 0.30 {
            return (0.0, 0.0);
        }
        let to = reach::stooped(standing, up, held) - standing;
        let full = leaning(to.dot(forward).max(0.0));
        // (Sunk to what stands hip-high as to the ground, he knelt in the air.)
        let stands = (held - feet).dot(up) > STANDS;
        let deepest = (deepest() - self.drop).max(0.0);
        let sinks = |down: f64| if stands { down.min(EASED) } else { down };
        let down = (-to.dot(up) - lowered(full)).clamp(0.0, deepest);
        let short = |share: f64| {
            let (on, lowered) = ahead(share * full);
            short_of(forward * on - up * (lowered + sinks(share * down)))
        };
        let share = if short(1.0) > 0.0 {
            // Even full stoop cannot reach it (e.g. held far out ahead): pick the stoop share that
            // actually minimizes the shortfall instead of blindly slamming a full squat.
            let mut best = (0.0, standing_short);
            for k in 1..=16 {
                let s = f64::from(k) / 16.0;
                let v = short(s);
                if v < best.1 - 1e-4 {
                    best = (s, v);
                }
            }
            if best.0 >= 1.0 {
                // Down all the way and still short: bent over further, as far as it takes.
                let lean = |k: u32| full + (CROUCHED - full) * f64::from(k) / 12.0;
                let over = |k: &u32| {
                    let (on, lowered) = ahead(lean(*k));
                    short_of(forward * on - up * (lowered + sinks(down))) <= 0.0
                };
                return (lean((0..12).find(over).unwrap_or(12)), sinks(down));
            }
            best.0
        } else {
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..12 {
                let mid = 0.5 * (lo + hi);
                if short(mid) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            hi
        };
        (share * full, sinks(share * down))
    }

    /// The arms of the drawn `bones` reaching where the hands hold, blended in and out (`dt`
    /// since the last frame, the body upright along `up`, facing `forward`, on `ground`).
    pub(super) fn reach_out(
        &mut self,
        mut bones: Vec<Frame64>,
        (up, forward): (DVec3, DVec3),
        dt: f64,
        ground: &dyn Ground,
    ) -> Vec<Frame64> {
        let step = if self.holding { dt } else { -dt } / REACHING;
        self.reaching = (self.reaching + step).clamp(0.0, 1.0);
        let Some(load) = self.held.clone().filter(|_| self.reaching > 0.0) else {
            (self.held, self.holds) = (None, [Hold::Relaxed; 2]);
            self.take_anew();
            return bones;
        };
        if self.holding {
            self.held_for += dt;
            self.choose_holds(&load, &bones[1], (up, forward), ground);
        }
        let torso = bones[1];
        let load = self.with_trunk(load, &torso, (up, forward));
        let w = self.reaching * self.reaching * (3.0 - 2.0 * self.reaching);
        let mut strain = 0.0f64;
        for side in 0..2 {
            let Some(want) = self.chosen[side] else {
                (self.grasps[side], self.swivels[side]) = (None, None);
                self.holds[side] = Hold::Relaxed;
                continue;
            };
            // Slid to in the load's frame (it moves with the load at once).
            let local = match self.grasps[side] {
                Some(was) if self.holding => slide(was.frame, want.frame, (SLIDE, SLIDE_TURN), dt),
                Some(was) => was.frame,
                None => want.frame,
            };
            self.grasps[side] = Some(Reach {
                hold: want.hold,
                frame: local,
            });
            self.holds[side] = if w > 0.5 { want.hold } else { Hold::Relaxed };
            let arm = Reached {
                side,
                torso: &torso,
                rest: self.hands[side].rest(want.hold),
                held: load.frame * local,
                up,
                forward,
            }
            .arm(self.swivels[side], dt);
            self.swivels[side] = Some(arm.at);
            strain = strain.max(arm.strain + arm.short / SHORT_IS);
            blend_arm(&mut bones, side, &arm.bones, w);
        }
        let now = trunk_turn(up, forward, self.twist[0]).inverse() * load.frame.rotation;
        let [so, was] = self.turned_so;
        let turned = so.angle_between(now) > TURNED && was.angle_between(now) < TURNING * dt;
        self.turned_so[1] = now;
        self.uneasy = if self.bends_to_work() {
            0.0 // (Swung, it holds it as it did.)
        } else if strain > UNEASY || (turned && self.holding) {
            self.uneasy + dt
        } else {
            0.0
        };
        bones
    }

    /// Forgets the holds: the next load is taken anew.
    pub(super) fn take_anew(&mut self) {
        (self.grasps, self.chosen, self.swivels) = ([None; 2], [None; 2], [None; 2]);
        (self.held_for, self.uneasy, self.grounded) = (0.0, 0.0, false);
    }

    /// Chooses the hands' holds on `load` (`grasp_choose.rs`): as it is taken, for how it will be
    /// carried; again only when the arms cannot hold it so ([`UNEASY`], [`FOR`]: turned, or held
    /// out), or when it comes to the ground, or goes into a vice, with a hand under it.
    fn choose_holds(
        &mut self,
        load: &Load,
        torso: &Frame64,
        (up, forward): (DVec3, DVec3),
        ground: &dyn Ground,
    ) {
        let taken = self.chosen[0].is_none();
        if !taken && self.held_for > FOR {
            let low = (self.chosen.iter().flatten())
                .map(|c| {
                    let p = (load.frame * c.frame).position;
                    ground
                        .under(p + up * 0.5, up)
                        .map_or(f64::INFINITY, |(g, _)| (p - g).dot(up))
                })
                .fold(f64::INFINITY, f64::min);
            let grounded = low < if self.grounded { LIFTED } else { CLEAR };
            if grounded != self.grounded {
                self.grounded = grounded;
                self.uneasy = f64::INFINITY;
            }
        }
        if !taken && self.uneasy < FOR && !self.goes_in(load) {
            return;
        }
        let shape = Shape::of(load);
        // (Taken: standing upright, the trunk square, as it will be carried.)
        let trunk = DQuat::from_axis_angle(up, self.twist[0]) * forward;
        let feet = self.centre - up * character::heights().0;
        let (frame, torso) = if taken {
            (
                load.borne(self.centre, up, trunk),
                Frame64::new(feet, trunk_turn(up, trunk, 0.0)),
            )
        } else {
            (load.frame, *torso)
        };
        let body = Reaching {
            torso,
            up,
            forward: if taken { trunk } else { forward },
        };
        let hands = (&self.hands, self.fingers.as_deref());
        self.chosen = load.choose(frame, &shape, &body, hands, self.grounded);
        self.turned_so[0] = trunk_turn(up, forward, self.twist[0]).inverse() * frame.rotation;
        self.uneasy = -AGAIN; // (Not again at once.)
    }
}

/// How far the shoulders come forward leaning `lean` (rad) at the hips and the waist (m).
pub(super) fn ahead(lean: f64) -> (f64, f64) {
    let ((on, down), _) = leant(lean);
    (on, down)
}

/// Leaning `lean` (rad), how far the shoulders come forward and down (m), and how fast they come
/// forward with the lean (m/rad). The trunk's lower part (hips to waist) turns by the hips'
/// share of the lean, its upper part (waist to shoulders) by all of it: each a turn about the
/// body's side, its parts' y up and z forward turned (y cos a − z sin a, y sin a + z cos a).
fn leant(lean: f64) -> ((f64, f64), f64) {
    let joints = bones::joints();
    let mid = |a: usize, b: usize| 0.5 * (joints[a].2 + joints[b].2);
    let (hips, waist, shoulders) = (
        mid(skeleton::HIP[0], skeleton::HIP[1]),
        joints[0].2,
        mid(SHOULDER[0], SHOULDER[1]),
    );
    let (lower, upper) = (waist - hips, shoulders - waist);
    let hips_share = 1.0 - BACK_SHARE;
    let (s1, c1) = creeer_math::det::sin_cos(hips_share * lean);
    let (s2, c2) = creeer_math::det::sin_cos(lean);
    let z = lower.y * s1 + lower.z * c1 + upper.y * s2 + upper.z * c2;
    let y = lower.y * c1 - lower.z * s1 + upper.y * c2 - upper.z * s2;
    let rate = hips_share * (lower.y * c1 - lower.z * s1) + upper.y * c2 - upper.z * s2;
    ((z - lower.z - upper.z, lower.y + upper.y - y), rate)
}

/// The lean that brings the shoulders `on` forward (rad), at most [`MOST_STOOP`]: by Newton's
/// method from upright (the shoulders come forward ever more slowly with the lean, so it
/// closes in from below).
fn leaning(on: f64) -> f64 {
    if ahead(MOST_STOOP).0 <= on {
        return MOST_STOOP;
    }
    let mut lean = 0.0;
    for _ in 0..8 {
        let ((at, _), rate) = leant(lean);
        lean = (lean + (on - at) / rate.max(1e-6)).min(MOST_STOOP);
    }
    lean
}

/// How far the shoulders come down leaning `lean` (m).
fn lowered(lean: f64) -> f64 {
    ahead(lean).1
}

/// How high the hips are above the ankles standing (m).
fn hip_height() -> f64 {
    let joints = bones::joints();
    joints[skeleton::HIP[0]].2.y - joints[skeleton::ANKLE[0]].2.y
}

/// Arm `side` of `bones` turned `w` of the way at each joint (shoulder, elbow, wrist) to the
/// arm `ik`, then posed from the torso again (so it stays one arm while it blends).
pub(super) fn blend_arm(bones: &mut [Frame64], side: usize, ik: &[Frame64; 3], w: f64) {
    let segments = [[3, 4, 5], [9, 10, 11]][side];
    if w >= 1.0 {
        for (k, &segment) in segments.iter().enumerate() {
            bones[segment] = ik[k];
        }
        return;
    }
    let joints = bones::joints();
    let at = [SHOULDER[side], ELBOW[side], ELBOW[side] + 1].map(|j| joints[j].2);
    let mut parent = bones[1];
    let (mut drawn_parent, mut ik_parent) = (bones[1], bones[1]);
    for (k, &segment) in segments.iter().enumerate() {
        let drawn = drawn_parent.rotation.inverse() * bones[segment].rotation;
        let wanted = ik_parent.rotation.inverse() * ik[k].rotation;
        let turn = drawn.slerp(wanted, w).normalize();
        (drawn_parent, ik_parent) = (bones[segment], ik[k]);
        bones[segment] = then(&parent, &about(at[k], turn));
        parent = bones[segment];
    }
}
