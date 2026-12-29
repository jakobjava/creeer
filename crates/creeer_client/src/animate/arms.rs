//! The arms reaching what the hands hold (G2.10, ADR-0036; within a person's limits since
//! ADR-0128): two-bone inverse kinematics solved exactly as the legs are (`skeleton::Chain`),
//! the elbow's place on its circle about the line from shoulder to wrist chosen by the least
//! strain (Tolani, Goswami and Badler 2000): the wrist's bend and sideways bend, the forearm's
//! turn, the elbow away from where it hangs, and the forearm in the trunk each cost.
//!
//! No joint is drawn past its range: a hand asked to turn farther than the wrist and forearm
//! can turn it stays at their range, and beyond the arm's reach it points at what it holds as
//! straight as it goes. Half of the hand's turn is the forearm's own (the radius turns about
//! the ulna along its whole length), so the wrist is never wrung.

use super::skeleton::{Chain, ELBOW, SHOULDER, about, bend_and_turn, limb, then};
use super::winding::Shoulder;
use super::wrist::{TURN, Wrist};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// The elbow's most bend from straight (rad): the ragdoll's elbow's range (`ragdoll::LINKS`).
const ELBOW_MOST: f64 = 2.5;
/// Outward elbow flare share (relative to the sagittal elbow-down direction).
const POLE_OUT: f64 = 0.3;
/// The most the upper arm turns about itself either way, off the least way from hanging to where
/// it is (rad: 80°, of about 90° each way).
const ARM_TURN: f64 = 1.40;
/// Before the chest from the shoulder (m, the trunk's frame): where a hand always comes.
const BEFORE: DVec3 = DVec3::new(0.0, -0.25, 0.35);
/// How far the elbow swings in (to the trunk) and out from where it hangs (rad).
pub(super) const SWIVEL: (f64, f64) = (-0.7, 1.5);
/// How fast it swings there (rad/s).
pub(super) const SWINGING: f64 = 6.0;
/// How fast each of the wrist's and forearm's joints turns at most (rad/s), and how soon a hand
/// that stopped short of a hold comes all the way to it (1/s).
const FLICKING: f64 = 10.0;
const COMING: f64 = 4.0;
/// How fast an arm goes from one way of holding to another at most (rad/s, any of its bones).
const RUSHING: f64 = 20.0;
/// The places on its circle tried.
pub(super) const TRIED: u32 = 23;
/// The forearm's share of the hand's turn.
pub(super) const FOREARM: f64 = 0.5;
/// The trunk's half breadth and depth with a jacket on and half a sleeve beside it (m).
const TRUNK: (f64, f64) = (0.20, 0.155);

/// An arm placed.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    /// Its upper arm's, forearm's and hand's bones.
    pub bones: [Frame64; 3],
    /// How far short of where it holds the hand stops (m: beyond its reach).
    pub short: f64,
    /// How uneasy it is: about 1 with one joint at its range, more past it.
    pub strain: f64,
    /// Where the elbow is on its circle, and the wrist.
    pub at: Bent,
}

/// Where an arm's joints were: the elbow on its circle (rad out from where it hangs), the
/// wrist, and how much of the way from before the chest to the hold the hand came.
#[derive(Clone, Copy, Debug, Default)]
pub struct Bent {
    pub swivel: f64,
    wrist: Wrist,
    came: f64,
    /// Where it held, in the trunk.
    pub(super) held: DVec3,
    /// The upper arm in the trunk, the forearm on it and the hand on that.
    turns: [DQuat; 3],
}

/// What an arm reaches for: where the torso is drawn, its hand's hold's frame at rest
/// (`HandShape::rest`) and where that is to be (the world), the body's up and the way it faces.
#[derive(Clone, Copy, Debug)]
pub struct Reached<'a> {
    pub side: usize,
    pub torso: &'a Frame64,
    pub rest: Frame64,
    pub held: Frame64,
    pub up: DVec3,
    pub forward: DVec3,
}

/// How deep `p` is in the trunk of a drawn `torso`, a sleeve's half thickness counted (0 clear;
/// 1 on its axis).
pub fn in_trunk(torso: &Frame64, p: DVec3) -> f64 {
    let q = torso.inverse().transform_point(p);
    if !(0.85..1.5).contains(&q.y) {
        return 0.0;
    }
    let round = DVec3::new(q.x / TRUNK.0, 0.0, q.z / TRUNK.1).length();
    (1.0 - round).max(0.0)
}

impl Reached<'_> {
    /// Its joints at rest: shoulder, elbow, wrist.
    pub(super) fn joints(&self) -> [DVec3; 3] {
        let joints = bones::joints();
        let e = ELBOW[self.side];
        [joints[SHOULDER[self.side]].2, joints[e].2, joints[e + 1].2]
    }

    /// The upper arm and forearm with the wrist at `wrist`, the elbow `swivel` out from where
    /// it hangs, and where the wrist then is.
    fn limb(&self, wrist: DVec3, swivel: f64) -> ([Frame64; 2], DVec3) {
        self.limb_to(self.joints()[2], wrist, swivel)
    }

    /// As [`Self::limb`], with the forearm's end at `w` at rest (a hand held rigid on it) at
    /// `wrist`.
    pub(super) fn limb_to(&self, w: DVec3, wrist: DVec3, swivel: f64) -> ([Frame64; 2], DVec3) {
        let [s, e, _] = self.joints();
        let shoulder = self.torso.transform_point(s);
        let chain = Chain::new(s, e, w);
        let off = chain.off_straight((wrist - shoulder).length());
        // Flexed forward from straight (a turn about −x, as `upper.rs` bends the elbow).
        let bend = chain.straightest - off.min(ELBOW_MOST);
        let left = self.up.cross(self.forward).normalize_or(DVec3::X);
        let out = if self.side == 0 { -left } else { left };
        let way = wrist - shoulder;
        // Below the line from shoulder to wrist (back when hanging, down when reaching ahead,
        // forward when reaching up), and out from it by the swivel.
        // (Straight across, left or right of that line is no way at all: down.)
        let line = way.try_normalize().unwrap_or(-self.up);
        let level = line.dot(left);
        let below = (left.cross(line) - self.up.reject_from(line) * level * level)
            .try_normalize()
            .unwrap_or(-self.up);
        let pole = below + out * POLE_OUT;
        let hinge = way.cross(pole).try_normalize().unwrap_or(left);
        // (Out: the sense about the line that takes the pole towards `out`.)
        let sense = left.dot(out);
        let hinge = DQuat::from_axis_angle(line, swivel * sense) * hinge;
        limb([s, e, w], bend, (shoulder, wrist), hinge, -self.up)
    }

    /// The hand turned `turn` off the forearm `fore`: its parts.
    pub(super) fn wrist(&self, fore: &Frame64, turn: DQuat) -> Wrist {
        let (along, across, palm) = self.axes();
        // (Bent where the forearm's turn has carried the wrist: about the axes at rest, a palm
        // turned down bent 70° to the side.)
        let (bend, turn) = bend_and_turn(fore.rotation.inverse() * turn, along);
        Wrist {
            bend: bend.dot(across),
            side: bend.dot(palm),
            turn,
        }
    }

    /// The turn off the forearm `fore` whose parts are `w`.
    pub(super) fn turned(&self, fore: &Frame64, w: Wrist) -> DQuat {
        let (along, across, palm) = self.axes();
        let swing = DQuat::from_scaled_axis(across * w.bend + palm * w.side);
        (fore.rotation * DQuat::from_axis_angle(along, w.turn) * swing).normalize()
    }

    /// At rest: along the forearm, across the palm (the wrist bends about it) and out of it.
    pub(super) fn axes(&self) -> (DVec3, DVec3, DVec3) {
        let [_, e, w] = self.joints();
        let along = (w - e).normalize();
        // (The hand's own, whatever it holds and how; the way the hold's lies.)
        let across = DVec3::Z.reject_from(along).normalize();
        let across = across * (self.rest.rotation * DVec3::Y).dot(across).signum();
        (along, across, along.cross(across))
    }

    /// How uneasy the arm is with its wrist at `wrist` and its hand turned `turn`, the elbow
    /// `swivel` out: near nothing at ease, about 1 with a joint at its range.
    fn strain(&self, wrist: DVec3, turn: DQuat, swivel: f64) -> f64 {
        let ([upper, fore], reached) = self.limb(wrist, swivel);
        let w = self.wrist(&fore, turn);
        let shoulder = Shoulder::of(self.side, self.torso.rotation, upper.rotation);
        let (arm, past) = (shoulder.turned, shoulder.past());
        // (At ease within about two thirds of the range: past it, uneasy ever faster.)
        let share = |x: f64, most: f64| {
            let s = x.abs() / most;
            s * s * (1.0 + s * s) + 20.0 * (s - 1.0).clamp(0.0, 3.0)
        };
        let elbow = fore.transform_point(self.joints()[1]);
        let trunk = [0.0, 0.35, 0.7, 1.0]
            .map(|t| in_trunk(self.torso, elbow.lerp(reached, t)))
            .into_iter()
            .fold(0.0, f64::max);
        share(w.share(), 1.0)
            + share(w.turn, TURN)
            + share((arm.abs() - 0.7 * ARM_TURN).max(0.0), 0.3 * ARM_TURN)
            + 0.35 * swivel * swivel
            + 25.0 * trunk
            + 20.0 * past
    }

    /// Whether no joint is past a person's range, the elbow `swivel` out.
    pub(super) fn able(&self, swivel: f64) -> bool {
        let turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        let ([upper, fore], _) = self.limb(self.wrist_at(turn), swivel);
        let w = self.wrist(&fore, turn);
        let shoulder = Shoulder::of(self.side, self.torso.rotation, upper.rotation);
        shoulder.past() <= 0.0
            && w.share() <= 1.0
            && w.turn.abs() <= TURN
            && shoulder.turned.abs() <= ARM_TURN
    }

    /// Whether its shoulder goes where the hand holds, the elbow `swivel` out.
    pub(super) fn goes(&self, swivel: f64) -> bool {
        let turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        let ([upper, _], _) = self.limb(self.wrist_at(turn), swivel);
        Shoulder::of(self.side, self.torso.rotation, upper.rotation).past() <= 0.0
    }

    /// How uneasy it is with the elbow `swivel` out.
    pub(super) fn uneasy(&self, swivel: f64) -> f64 {
        let turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        self.strain(self.wrist_at(turn), turn, swivel)
    }

    /// The wrist's place with the hand turned `turn`.
    fn wrist_at(&self, turn: DQuat) -> DVec3 {
        self.held.position + turn * (self.joints()[2] - self.rest.position)
    }

    /// The least strain it can be held with, and the elbow's place for it, `tried` places tried,
    /// and between them where the strain about the best is least. (From one place to the next
    /// alone, the elbow of a hand moving went in jerks of 0.1 rad.)
    pub fn easiest(&self, tried: u32) -> (f64, f64) {
        let turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        let wrist = self.wrist_at(turn);
        let step = (SWIVEL.1 - SWIVEL.0) / f64::from(tried - 1);
        let at = |k: u32| SWIVEL.0 + step * f64::from(k);
        let strain = |k: u32| self.strain(wrist, turn, at(k));
        let (mut best, mut before, mut sides) = ((f64::MAX, 0), f64::MAX, [f64::MAX; 2]);
        for k in 0..tried {
            let now = strain(k);
            if k == best.1 + 1 {
                sides[1] = now;
            }
            if now < best.0 {
                (best, sides) = ((now, k), [before, f64::MAX]);
            }
            before = now;
        }
        let (least, k) = best;
        let (down, up) = (sides[0] - least, sides[1] - least);
        let off = if sides[0] < f64::MAX && sides[1] < f64::MAX && down + up > 0.0 {
            0.5 * (down - up) / (down + up)
        } else {
            0.0
        };
        (least, at(k) + step * off)
    }

    /// The forearm's ends (elbow, wrist) with the elbow `swivel` out, and how far short of where
    /// it holds the hand stops (m).
    pub fn forearm(&self, swivel: f64) -> ([DVec3; 2], f64) {
        let turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        let wrist = self.wrist_at(turn);
        let ([_, fore], reached) = self.limb(wrist, swivel);
        let elbow = fore.transform_point(self.joints()[1]);
        ([elbow, reached], (wrist - reached).length())
    }

    /// Whether the hand gets there with the elbow `swivel` out: the arm long enough, and the
    /// shoulder not turned past a person's.
    pub fn reaches(&self, swivel: f64) -> bool {
        let arm = self.placed(swivel, None);
        let shoulder = Shoulder::of(self.side, self.torso.rotation, arm.bones[0].rotation);
        arm.short < 1e-3 && shoulder.past() <= 0.0
    }

    /// The arm placed so the hand holds there, its joints having been as `was` `dt` ago (at
    /// once where it is easiest, if it was nowhere). Where its shoulder does not go it stops
    /// short: as far from before the chest towards it as the arm goes.
    pub fn arm(&self, was: Option<Bent>, dt: f64) -> Arm {
        let (_, best) = self.easiest(TRIED);
        let swivel = was.map_or(best, |was| {
            was.swivel + (best - was.swivel).clamp(-SWINGING * dt, SWINGING * dt)
        });
        self.with_elbow(swivel, was, dt)
    }

    /// The same with its elbow `swivel` out.
    pub(super) fn with_elbow(&self, swivel: f64, was: Option<Bent>, dt: f64) -> Arm {
        let wrist = was.map(|was| (was.wrist, FLICKING * dt));
        let easy = self.torso.transform_point(self.joints()[0]) + self.torso.rotation * BEFORE;
        let placed = |t: f64| {
            let held = Frame64::new(easy.lerp(self.held.position, t), self.held.rotation);
            let mut arm = Self { held, ..*self }.placed(swivel, wrist);
            arm.short += (self.held.position - held.position).length();
            arm.at.came = t;
            arm.at.held = self.torso.inverse().transform_point(self.held.position);
            arm
        };
        let past =
            |arm: &Arm| Shoulder::of(self.side, self.torso.rotation, arm.bones[0].rotation).past();
        let most = was.map_or(1.0, |was| (was.came + COMING * dt).min(1.0));
        let mut arm = placed(most);
        if past(&arm) > 0.0 {
            let (mut lo, mut hi) = (0.0, most);
            for _ in 0..8 {
                let mid = 0.5 * (lo + hi);
                let end = if past(&placed(mid)) > 0.0 {
                    &mut hi
                } else {
                    &mut lo
                };
                *end = mid;
            }
            arm = placed(lo);
        }
        self.no_faster(&mut arm, was.map(|was| was.turns), dt);
        let turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        arm.strain = self.strain(self.wrist_at(turn), turn, swivel);
        arm
    }

    /// `arm` as far on its way from where its joints were (`was`) as an arm goes in `dt`.
    fn no_faster(&self, arm: &mut Arm, was: Option<[DQuat; 3]>, dt: f64) {
        let [a, b, c] = arm.bones.map(|b| b.rotation);
        let mut turns = [
            self.torso.rotation.inverse() * a,
            a.inverse() * b,
            b.inverse() * c,
        ]
        .map(DQuat::normalize);
        if let Some(was) = was {
            // (Each bone's turn in the trunk: its own joint's and those above it.)
            let (mut from, mut to, mut most) = (DQuat::IDENTITY, DQuat::IDENTITY, 0.0f64);
            for k in 0..3 {
                (from, to) = ((from * was[k]).normalize(), (to * turns[k]).normalize());
                most = most.max(from.angle_between(to));
            }
            if most > RUSHING * dt {
                let mut parent = *self.torso;
                for (k, at) in self.joints().into_iter().enumerate() {
                    turns[k] = was[k].slerp(turns[k], RUSHING * dt / most).normalize();
                    parent = then(&parent, &about(at, turns[k]));
                    arm.bones[k] = parent;
                }
            }
        }
        arm.at.turns = turns;
    }

    /// The arm with its elbow `swivel` out and its hand turned as far as its joints let it, and
    /// from where the wrist `was` no more than so far (rad), about where it holds.
    fn placed(&self, swivel: f64, was: Option<(Wrist, f64)>) -> Arm {
        let mut turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        let (wanted, mut wrist) = (turn, Wrist::default());
        let mut limb = self.limb(self.wrist_at(turn), swivel);
        // (The forearm moves with the wrist, so some times over.)
        for _ in 0..5 {
            let to = self.wrist(&limb.0[1], wanted).within();
            wrist = was.map_or(to, |(was, most)| was.towards(to, most));
            turn = self.turned(&limb.0[1], wrist);
            limb = self.limb(self.wrist_at(turn), swivel);
        }
        let ([upper, fore], reached) = limb;
        let short = (self.wrist_at(turn) - reached).length();
        // (Off the forearm where it came to be: never past its range.)
        let turn = self.turned(&fore, wrist);
        let [_, e, w] = self.joints();
        let own = DQuat::from_axis_angle((w - e).normalize(), FOREARM * wrist.turn);
        Arm {
            bones: [
                upper,
                then(&fore, &about(e, own)),
                Frame64::new(reached - turn * w, turn),
            ],
            short,
            strain: 0.0,
            at: Bent {
                swivel,
                wrist,
                came: 1.0,
                held: DVec3::ZERO,
                turns: [DQuat::IDENTITY; 3],
            },
        }
    }
}

/// How far arm `side` reaches from its shoulder to its hand's hold frame `rest` (at rest:
/// `HandShape::rest`), as straight as it goes (m).
pub fn arm_reach(side: usize, rest: Frame64) -> f64 {
    let joints = bones::joints();
    let (s, e, w) = (
        joints[SHOULDER[side]].2,
        joints[ELBOW[side]].2,
        joints[ELBOW[side] + 1].2,
    );
    let chain = Chain::new(s, e, w);
    chain.span(chain.straightest) + (rest.position - w).length()
}

#[cfg(test)]
#[path = "arms_tests.rs"]
pub(super) mod tests;
