//! The free hand on what the other strikes (ADR-0128, decision 7), as drawn: while the server
//! says it holds a thing down (`Carried::steadies`), the body stoops to it and the left hand
//! goes to it, takes hold where it can best (`grasp_choose.rs`) and closes on it; then goes back.

use super::State;
use super::arms::{Reached, arm_reach};
use super::facing;
use super::grasp::{Load, Reach, Reaching, Shape, slide};
use super::hands::Hold;
use super::holding::{BACK_SHARE, CROUCHED, EASED, EASY, REACHING, ahead, blend_arm, deepest};
use super::skeleton::{ANKLE, ANKLE_UP, BACK, HIP, KNEE, SHOULDER, shortest_leg};
use super::wield::STRIKES_AT;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::{self, bones};

/// The free hand (the left).
const FREE: usize = 1;
/// How far the trunk turns bent all the way down, to bring that shoulder to it (rad: 25°, of the
/// trunk's 30° each way: the striking hand comes to it too).
const SHOULDER_ON: f64 = 0.44;

/// How far the eyes are from the hips (m: they come on by its sine as the trunk leans); how far
/// short of what the free hand steadies the trunk's end stays (the neck bent, the head comes on by
/// most of this: with less, the eyes were past it and looked at their own back; 2026-12-31); and
/// the most the hips go back for it.
const EYES: f64 = 0.69;
const BEHIND: f64 = 0.36;
const MOST_BACK: f64 = 0.2;
/// The most they go on to what lies further off, kneeling (m: the server's, `steadying.rs`).
const KNEEL_ON: f64 = 0.4;
/// A blow this far short of what it strikes with the body all the way down is not stooped to (m).
const OUT_OF_REACH: f64 = 0.25;
/// The most the hips fold (rad: 123°), and how high a knee's joint is, knelt on (m).
const HIP_MOST: f64 = 2.15;
const KNELT: f64 = 0.06;
/// The cosine off the trunk's own up past which no arm goes.
const OVERHEAD: f64 = 0.9;
/// The most the body leans to what it strikes above its shoulders (rad).
const LEANT_UP: f64 = 0.35;
/// How many leans, depths and places of the hips are tried.
const LEANS: u32 = 10;
const DROPS: u32 = 8;
const WAYS: u32 = 9;
/// How many times it is then looked for closer about the best.
const CLOSER: u32 = 4;
/// How far its fingertips are from where the hand holds, and how far under it, the hand level,
/// their skin is: a hand at rest is a little curled (m).
const FINGERS: f64 = 0.16;
const FINGERTIP: f64 = 0.036;
/// How much of that is to spare (m).
const SPARE: f64 = 0.008;
/// How much longer coming back from it takes than going to it.
const RISING: f64 = 2.0;
/// How fast the hand slides to another hold (m/s, rad/s), as `holding.rs`'s.
const SLIDING: (f64, f64) = (1.7, 12.0);

/// What the free hand steadies: the thing, whether it still does, how far the arm has gone to it
/// (0 to 1), its hold in the thing's frame, and the elbow's place.
#[derive(Clone, Debug, Default)]
pub(super) struct Steady {
    thing: Option<Load>,
    on: bool,
    /// It is held up before the body, not where it lies (ADR-0170).
    up: bool,
    reaching: f64,
    hold: Option<Reach>,
    /// Where the hand is now in the thing's frame, on its way to that hold.
    at: Option<Frame64>,
    swivel: Option<super::arms::Bent>,
}

impl super::Animator {
    /// What character `key`'s free hand holds down this frame, if anything.
    pub fn steadying(&mut self, key: u32, thing: Option<&(Load, bool)>) {
        let Some(s) = self.states.get_mut(&key).map(|s| &mut s.steady) else {
            return;
        };
        s.on = thing.is_some();
        if let Some((thing, up)) = thing {
            s.hold = s.hold.take().filter(|_| s.up == *up);
            s.up = *up;
            // Another thing, or this one knapped into another shape (or made a body by the
            // blow): held anew, from where the hand is.
            if let Some(was) = &s.thing
                && (was.id != thing.id || was.half != thing.half)
            {
                s.at = s.at.map(|at| thing.frame.inverse() * was.frame * at);
                s.hold = None;
            }
            s.thing = Some(thing.clone());
        }
    }
}

impl Steady {
    /// How far the free arm has gone to it (0 to 1).
    pub(super) fn reaching(&self) -> f64 {
        self.reaching
    }

    /// The top of what it steadies.
    pub(super) fn top(&self, up: DVec3) -> Option<DVec3> {
        let thing = self.thing.as_ref()?;
        let way = thing.frame.rotation.inverse() * up;
        let high = Shape::of(thing).support(way) - way.dot(thing.centre);
        Some(thing.frame.transform_point(thing.centre) + up * high)
    }

    /// What it holds down where it lies, while it does.
    fn lying(&self) -> Option<&Load> {
        self.thing.as_ref().filter(|_| self.on && !self.up)
    }

    /// Where that is.
    pub(super) fn at_work(&self) -> Option<DVec3> {
        self.lying().map(Load::held)
    }
}

impl super::Animator {
    /// Where what character `key`'s free hand steadies is, while it does.
    pub fn steadied(&self, key: u32) -> Option<DVec3> {
        self.states.get(&key)?.steady.at_work()
    }
}

/// With the hips `down` and `back` of where they stand (m), the feet where they are, up on their
/// toes as far as the ankles need: how far the thighs come up before the body (rad), how high
/// the knees are, and how much nearer the ankles the hips would be than the knees fold (m).
fn squatting(down: f64, back: f64) -> (f64, f64, f64) {
    let at = |j: [usize; 2]| bones::joints()[j[0]].2;
    let (hip, knee, ankle) = (at(HIP), at(KNEE), at(ANKLE));
    let (thigh, shank) = ((hip - knee).length(), (knee - ankle).length());
    let hip = DVec3::new(0.0, hip.y - down, hip.z - back);
    let toe = DVec3::new(0.0, 0.0, super::feet::TOE_EDGE);
    let flat = DVec3::new(0.0, ankle.y, ankle.z) - toe;
    let mut found = (0.0, 0.0, 0.0);
    for k in 0..=14 {
        let up = 0.1 * f64::from(k);
        let ankle = toe + DQuat::from_rotation_x(up) * flat;
        let to = ankle - hip;
        let far = to.length().clamp(1e-6, thigh + shank);
        let along = (thigh * thigh - shank * shank + far * far) / (2.0 * far);
        let out = (thigh * thigh - along * along).max(0.0).sqrt();
        let way = to / far;
        let knee = way * along + DVec3::new(0.0, way.z, -way.y) * out;
        let shin = hip + knee - ankle;
        found = (
            creeer_math::det::atan2(knee.z, -knee.y),
            hip.y + knee.y,
            (shortest_leg() - far).max(0.0),
        );
        if creeer_math::det::atan2(shin.z, shin.y) <= ANKLE_UP + up {
            break;
        }
    }
    found
}

impl State {
    /// How far the body stoops to what the free hand steadies and the other strikes: its lean
    /// (rad), and how far the hips go down and back (m; on, less than nothing, kneeling to what
    /// is further off), and how far the trunk turns its free shoulder to it (rad). Of the ways each is within its hand's easy reach and the eyes stay short
    /// of it, the least bent: down on the haunches or the knees with the back as straight as
    /// reaches it, as people work at the ground. (The hips back first, he bent double with them
    /// in the air: the user, 2026-12-23.)
    pub(super) fn stoop_to_steady(&self, up: DVec3, forward: DVec3) -> [f64; 4] {
        let steadied = self.steady.lying();
        // Each from its shoulder drawn standing (the model's frame: x its left, y up, z the way
        // it faces), and how far that arm reaches easily.
        let feet = self.centre - up * (character::heights().0 + self.drop);
        let left = up.cross(forward).normalize_or(DVec3::X);
        let from = |side: usize, at: DVec3, hold: Hold, easy: f64| {
            let s = bones::joints()[SHOULDER[side]].2;
            let to = at - (feet + left * s.x + up * s.y + forward * s.z);
            (to, easy * arm_reach(side, self.hands[side].rest(hold)), s.x)
        };
        let free = steadied.map(|thing| match self.steady.hold {
            Some(h) => from(FREE, (thing.frame * h.frame).position, h.hold, EASY),
            None => from(FREE, thing.held(), Hold::Open, EASY),
        });
        let strikes = (self.strikes_at(up)).map(|at| from(1 - FREE, at, Hold::Open, STRIKES_AT));
        let on = match (steadied, self.strikes_at(up)) {
            (Some(thing), _) => thing.held(),
            (None, Some(at)) => at,
            (None, None) => return [0.0; 4],
        };
        let reaches: Vec<(DVec3, f64, f64)> = free.into_iter().chain(strikes).collect();
        let on = (on - self.centre).dot(forward);
        // (The trunk turned by `turn`, leant by `lean`: a shoulder `x` aside goes on along the
        // way the chest faces.)
        let short_of = |moved: DVec3, lean: f64, turn: f64| {
            let (s, c) = creeer_math::det::sin_cos(turn);
            let (ls, lc) = creeer_math::det::sin_cos(lean);
            let chest = forward * lc - up * ls;
            (reaches.iter())
                .map(|(to, easy, x)| {
                    let turned = chest * (x * s) + left * (x * (c - 1.0));
                    let to = *to - moved - turned;
                    // (Straight up over the head an arm goes no further: 154° from the trunk.)
                    let high = to.normalize_or(-up).dot(up * lc + forward * ls);
                    (to.length() - easy).max(0.0) + (high - OVERHEAD).max(0.0)
                })
                .fold(0.0, f64::max)
        };
        // (What stands at the hips or higher is leant to on both feet, the knees no more than eased:
        // sunk to it as to the ground, he knelt in the air.)
        let stands = steadied.is_none()
            && self
                .strikes_at(up)
                .is_some_and(|a| !self.strikes_low(a, up));
        let deepest = (deepest() - self.drop).max(0.0);
        let deepest = if stands { deepest.min(EASED) } else { deepest };
        let kneel_on = if stands { 0.0 } else { KNEEL_ON };
        // (To strike above the shoulders the body stays nearly upright: the arm goes up.)
        let high = steadied.is_none() && strikes.is_some_and(|(to, ..)| to.dot(up) > 0.0);
        let most = if high { LEANT_UP } else { CROUCHED };
        // How good a stoop is: its lean, the hips' drop and way back, with the legs as they fold
        // then; how far short it leaves the hands, and the trunk's turn.
        let good = |[lean, down, back]: [f64; 3], (thigh, knee, tight), than: f64| {
            let ((ahead, lowered), eyes) = (ahead(lean), EYES * creeer_math::det::sin(lean));
            let past = (eyes - back - (on - BEHIND)).max(0.0);
            // (The hips folded no further than they go, no knee in the ground.)
            let folded: f64 = (1.0 - BACK_SHARE) * lean + thigh - HIP_MOST;
            let sunk = f64::max(KNELT - knee, 0.0);
            let bent = lean * lean
                + 50.0 * folded.max(0.0)
                + 200.0 * (sunk + tight)
                + 0.1 * (down / deepest.max(1e-6)) * (down / deepest.max(1e-6))
                + 2.0 * back * back
                + 20.0 * past;
            // (Its arms are looked at only where it could be the best.)
            if bent >= than {
                return (bent, f64::MAX, 0.0);
            }
            let moved = forward * (ahead - back) - up * (lowered + down);
            let turned = SHOULDER_ON * lean / CROUCHED;
            // The shoulder of the hand further short turned to it, else both alike.
            let (short, turn) = [turned, 0.5 * turned, 0.0, -0.5 * turned]
                .into_iter()
                .map(|t| (short_of(moved, lean, t), t))
                .fold((f64::MAX, 0.0), |a, b| if b.0 < a.0 { b } else { a });
            (bent + 100.0 * short, short, turn)
        };
        // Looked for all over, coarsely, then ever closer about the best.
        let mut step = [
            most / f64::from(LEANS),
            deepest / f64::from(DROPS),
            (MOST_BACK + kneel_on) / f64::from(WAYS),
        ];
        let mut best = ((f64::MAX, f64::MAX, 0.0), [0.0; 3]);
        for (j, i) in (0..=DROPS).flat_map(|j| (0..=WAYS).map(move |i| (j, i))) {
            // (The hips go off the feet only as they go down.)
            let down = f64::from(j) * step[1];
            let back = (f64::from(i) * step[2] - kneel_on) * f64::from(j) / f64::from(DROPS);
            let legs = squatting(down, back);
            for k in 0..=LEANS {
                let at = [f64::from(k) * step[0], down, back];
                let is = good(at, legs, best.0.0);
                if is.0 < best.0.0 {
                    best = (is, at);
                }
            }
        }
        for _ in 0..CLOSER {
            step = step.map(|s| 0.5 * s);
            let about = best.1;
            for (j, i) in (-1..=1).flat_map(|j| (-1..=1).map(move |i| (j, i))) {
                let down = (about[1] + f64::from(j) * step[1]).clamp(0.0, deepest);
                let share = down / deepest.max(1e-6);
                let back =
                    (about[2] + f64::from(i) * step[2]).clamp(-kneel_on * share, MOST_BACK * share);
                let legs = squatting(down, back);
                for k in -1..=1 {
                    let lean = (about[0] + f64::from(k) * step[0]).clamp(0.0, most);
                    let is = good([lean, down, back], legs, best.0.0);
                    if is.0 < best.0.0 {
                        best = (is, [lean, down, back]);
                    }
                }
            }
        }
        let ((_, short, turn), [lean, down, back]) = best;
        // (Out of reach however low it gets, a blow is struck standing.)
        if steadied.is_none() && short > OUT_OF_REACH {
            return [0.0; 4];
        }
        [lean, down, back, turn]
    }

    /// The trunk turned (`turns`) by `turn`, the free shoulder on to what it steadies or the
    /// other to what it strikes, the head kept to the front.
    pub(super) fn turn_to_steady(&self, turns: &mut [DQuat; 14], turn: f64) {
        // (Turned aside already, only as far as the back still goes.)
        let most = facing::twist_most(BACK);
        let turn = turn.clamp(
            (self.twist[0] - most).min(0.0),
            (self.twist[0] + most).max(0.0),
        );
        turns[0] *= DQuat::from_rotation_y(-turn);
        turns[1] = DQuat::from_rotation_y(turn) * turns[1];
    }

    /// The free arm of the drawn `bones` on what it steadies, blended in and out.
    pub(super) fn steady_out(
        &mut self,
        mut bones: Vec<Frame64>,
        (up, forward): (DVec3, DVec3),
        dt: f64,
    ) -> Vec<Frame64> {
        // (Straightening up again takes its time.)
        let step = if self.steady.on { dt } else { -dt / RISING } / REACHING;
        self.steady.reaching = (self.steady.reaching + step).clamp(0.0, 1.0);
        let Some(thing) = (self.steady.thing.clone()).filter(|_| self.steady.reaching > 0.0) else {
            self.steady = Steady::default();
            return bones;
        };
        let torso = bones[1];
        if self.steady.hold.is_none() {
            let body = Reaching { torso, up, forward };
            let hands = (&self.hands, self.fingers.as_deref());
            // (It lies on something: no hand comes under it, nor its fingers into the ground.)
            let (shape, lies) = (Shape::of(&thing), !self.steady.up);
            self.steady.hold = thing
                .choose_with(FREE, thing.frame, &shape, &body, hands, lies)
                .map(|r| {
                    if !lies {
                        return r;
                    }
                    let down = thing.frame.rotation.inverse() * -up;
                    let low = shape.support(down);
                    // (Its fingers sloping down no further than ends them above the ground.)
                    let along = r.frame.rotation * DVec3::Z;
                    let high = low - down.dot(r.frame.position);
                    let steepest = ((high - FINGERTIP) / FINGERS).clamp(-1.0, 1.0);
                    let asin = creeer_math::det::asin;
                    let lift = asin(along.dot(down).clamp(-1.0, 1.0)) - asin(steepest);
                    let about = along.cross(-down).normalize_or(DVec3::X);
                    let tip = DQuat::from_axis_angle(about, lift.clamp(0.0, 0.7));
                    let r = Reach {
                        frame: Frame64::new(r.frame.position, tip * r.frame.rotation),
                        ..r
                    };
                    let to_thing = r.frame * self.hands[FREE].rest(Hold::Open).inverse();
                    let clear = |p: DVec3| {
                        let p = to_thing.transform_point(p);
                        shape.apart(p).min(low - down.dot(p))
                    };
                    let hold = hands.1.map(|f| Hold::Fitted(f.fit(FREE, &clear)));
                    Reach {
                        hold: hold.unwrap_or(r.hold),
                        ..r
                    }
                });
        }
        let Some(hold) = self.steady.hold else {
            return bones;
        };
        let at = (self.steady.at).map_or(hold.frame, |at| slide(at, hold.frame, SLIDING, dt));
        self.steady.at = Some(at);
        let s = self.steady.reaching;
        let w = s * s * (3.0 - 2.0 * s);
        self.holds[FREE] = if w > 0.5 { hold.hold } else { Hold::Relaxed };
        let rest = self.hands[FREE].rest(hold.hold);
        let reached = |held: Frame64| {
            Reached {
                side: FREE,
                torso: &torso,
                rest,
                held,
                up,
                forward,
            }
            .arm(self.steady.swivel, dt)
        };
        let held = thing.frame * at;
        let mut arm = reached(held);
        // (Where the wrist goes no further back, the fingertips would be in the ground the thing
        // lies on: the hand higher, on its fingers.)
        let ground = {
            let down = thing.frame.rotation.inverse() * -up;
            thing.frame.position.dot(up) - Shape::of(&thing).support(down)
        };
        let hand = arm.bones[2] * rest;
        let tips = hand.position + hand.rotation * DVec3::Z * FINGERS - up * FINGERTIP;
        let most = if self.steady.up { 0.0 } else { FINGERTIP };
        let under = (ground - SPARE - tips.dot(up)).clamp(0.0, most);
        if under > 0.0 {
            arm = reached(Frame64::new(held.position + up * under, held.rotation));
        }
        self.steady.swivel = Some(arm.at);
        blend_arm(&mut bones, FREE, &arm.bones, w);
        bones
    }
}

#[cfg(test)]
#[path = "steady_tests.rs"]
mod tests;
