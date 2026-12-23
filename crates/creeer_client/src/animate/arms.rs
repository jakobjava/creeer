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

use super::skeleton::bend_and_turn;
use super::skeleton::{Chain, ELBOW, SHOULDER, about, limb, then};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// The elbow's most bend from straight (rad): the ragdoll's elbow's range (`ragdoll::LINKS`).
const ELBOW_MOST: f64 = 2.5;
/// Outward elbow flare share (relative to the sagittal elbow-down direction).
const POLE_OUT: f64 = 0.3;
/// The most the wrist bends towards the palm or back, and to either side, and the forearm
/// turns either way from thumb up (rad): 70°, 30° and 80°. (Goniometer norms: 74° and 67°, 29°
/// and 39°; about 80° and 85°.)
pub const WRIST: f64 = 1.22;
pub const SIDEWAYS: f64 = 0.52;
pub const TURN: f64 = 1.40;
/// How far the elbow swings in (to the trunk) and out from where it hangs (rad).
const SWIVEL: (f64, f64) = (-0.7, 1.5);
/// How fast it swings there (rad/s).
const SWINGING: f64 = 6.0;
/// The places on its circle tried.
const TRIED: u32 = 23;
/// The forearm's share of the hand's turn.
const FOREARM: f64 = 0.5;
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
    /// Where the elbow is on its circle (rad out from where it hangs).
    pub swivel: f64,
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

/// The hand off the forearm: bent towards the palm (or back), sideways, and turned (rad).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wrist {
    bend: f64,
    side: f64,
    turn: f64,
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
    fn joints(&self) -> [DVec3; 3] {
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
    fn limb_to(&self, w: DVec3, wrist: DVec3, swivel: f64) -> ([Frame64; 2], DVec3) {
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
        let below = left.cross(way).try_normalize().unwrap_or(-self.up);
        let pole = below + out * POLE_OUT;
        let hinge = way.cross(pole).try_normalize().unwrap_or(left);
        let line = way.try_normalize().unwrap_or(-self.up);
        // (Out: the sense about the line that takes the pole towards `out`.)
        let sense = line.cross(below).dot(out).signum();
        let hinge = DQuat::from_axis_angle(line, swivel * sense) * hinge;
        limb([s, e, w], bend, (shoulder, wrist), hinge, -self.up)
    }

    /// The hand turned `turn` off the forearm `fore`: its parts.
    fn wrist(&self, fore: &Frame64, turn: DQuat) -> Wrist {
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
    fn turned(&self, fore: &Frame64, w: Wrist) -> DQuat {
        let (along, across, palm) = self.axes();
        let swing = DQuat::from_scaled_axis(across * w.bend + palm * w.side);
        (fore.rotation * DQuat::from_axis_angle(along, w.turn) * swing).normalize()
    }

    /// At rest: along the forearm, across the palm (the wrist bends about it) and out of it.
    fn axes(&self) -> (DVec3, DVec3, DVec3) {
        let [_, e, w] = self.joints();
        let along = (w - e).normalize();
        let across = (self.rest.rotation * DVec3::Y)
            .reject_from(along)
            .normalize_or(DVec3::Z);
        (along, across, along.cross(across))
    }

    /// How uneasy the arm is with its wrist at `wrist` and its hand turned `turn`, the elbow
    /// `swivel` out: near nothing at ease, about 1 with a joint at its range.
    fn strain(&self, wrist: DVec3, turn: DQuat, swivel: f64) -> f64 {
        let ([_, fore], reached) = self.limb(wrist, swivel);
        let w = self.wrist(&fore, turn);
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
        share(w.bend, WRIST)
            + share(w.side, SIDEWAYS)
            + share(w.turn, TURN)
            + 0.35 * swivel * swivel
            + 25.0 * trunk
    }

    /// The wrist's place with the hand turned `turn`.
    fn wrist_at(&self, turn: DQuat) -> DVec3 {
        self.held.position + turn * (self.joints()[2] - self.rest.position)
    }

    /// The least strain it can be held with, and the elbow's place for it, `tried` places tried.
    pub fn easiest(&self, tried: u32) -> (f64, f64) {
        let turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        let wrist = self.wrist_at(turn);
        let step = (SWIVEL.1 - SWIVEL.0) / f64::from(tried - 1);
        (0..tried)
            .map(|k| {
                let s = SWIVEL.0 + step * f64::from(k);
                (self.strain(wrist, turn, s), s)
            })
            .fold((f64::MAX, 0.0), |a, b| if b.0 < a.0 { b } else { a })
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

    /// The arm placed so the hand holds there, the elbow having been `was` out `dt` ago (at
    /// once where it is easiest, if it was nowhere).
    pub fn arm(&self, was: Option<f64>, dt: f64) -> Arm {
        let (_, best) = self.easiest(TRIED);
        let swivel = was.map_or(best, |was| {
            was + (best - was).clamp(-SWINGING * dt, SWINGING * dt)
        });
        let mut turn = (self.held.rotation * self.rest.rotation.inverse()).normalize();
        let strain = self.strain(self.wrist_at(turn), turn, swivel);
        // The hand turned as far as its joints let it, about where it holds: the forearm moves
        // with the wrist, so twice over.
        for _ in 0..3 {
            let ([_, fore], _) = self.limb(self.wrist_at(turn), swivel);
            let w = self.wrist(&fore, turn);
            let within = Wrist {
                bend: w.bend.clamp(-WRIST, WRIST),
                side: w.side.clamp(-SIDEWAYS, SIDEWAYS),
                turn: w.turn.clamp(-TURN, TURN),
            };
            if w == within {
                break;
            }
            turn = self.turned(&fore, within);
        }
        let wrist = self.wrist_at(turn);
        let ([upper, fore], reached) = self.limb(wrist, swivel);
        let [_, e, w] = self.joints();
        let own = FOREARM * self.wrist(&fore, turn).turn;
        let fore = then(
            &fore,
            &about(e, DQuat::from_axis_angle((w - e).normalize(), own)),
        );
        Arm {
            bones: [upper, fore, Frame64::new(reached - turn * w, turn)],
            short: (wrist - reached).length(),
            strain,
            swivel,
        }
    }
}

impl Reached<'_> {
    /// The arm swinging what its hand holds: where it holds at `held`'s place, the hand in line
    /// with the forearm but bent back `cock` (rad), the palm turned towards `to` as far as the
    /// forearm turns it (`held`'s own turn is not looked at).
    pub fn swung(&self, to: DVec3, cock: f64, swivel: f64) -> Arm {
        let [_, e, w] = self.joints();
        let (along, _, palm) = self.axes();
        let (mut turn, mut out) = (0.0, None);
        for _ in 0..5 {
            let wrist = Wrist {
                bend: cock,
                side: 0.0,
                turn,
            };
            let off = self.turned(&Frame64::IDENTITY, wrist);
            let end = w + off * (self.rest.position - w);
            let ([upper, fore], reached) = self.limb_to(end, self.held.position, swivel);
            out = Some((upper, fore, off, (self.held.position - reached).length()));
            // Turned about the forearm until the palm looks that way.
            let to = (fore.rotation.inverse() * to).reject_from(along);
            let about = palm.cross(to).dot(along);
            let want = creeer_math::det::atan2(about, palm.dot(to));
            // (Facing the other way altogether, not turned at all: held at the end of its range,
            // the hand flipped from one end to the other as the way it faced went by.)
            let most = 0.9 * TURN;
            turn = if want.abs() <= most {
                want
            } else {
                let past = (std::f64::consts::PI - want.abs()) / (std::f64::consts::PI - most);
                most * past * want.signum()
            };
        }
        let (upper, fore, off, short) = out.expect("solved");
        let hand = (fore.rotation * off).normalize();
        let wrist = fore.transform_point(w);
        let own = DQuat::from_axis_angle(along, FOREARM * turn);
        Arm {
            bones: [
                upper,
                then(&fore, &about(e, own)),
                Frame64::new(wrist - hand * w, hand),
            ],
            short,
            strain: 0.0,
            swivel,
        }
    }
}

/// Arm `side`'s hand turned off its forearm no further than a wrist and forearm go (blended
/// between two poses, each within them, it can be past both); `rest` its hold's frame at rest.
pub fn within_range(bones: &mut [Frame64], side: usize, rest: Frame64) {
    let [upper, fore, hand] = [[3, 4, 5], [9, 10, 11]][side];
    let arm = Reached {
        side,
        torso: &Frame64::IDENTITY,
        rest,
        held: rest,
        up: DVec3::Y,
        forward: DVec3::Z,
    };
    let [_, e, w] = arm.joints();
    let along = (w - e).normalize();
    // The forearm as its elbow alone bends it.
    let (elbow, wrist) = (
        bones[fore].transform_point(e),
        bones[fore].transform_point(w),
    );
    let bent = DQuat::from_rotation_arc(
        (bones[upper].rotation * along).normalize(),
        (wrist - elbow).normalize(),
    );
    let turn = (bent * bones[upper].rotation).normalize();
    let straight = Frame64::new(elbow - turn * e, turn);
    let was = arm.wrist(&straight, bones[hand].rotation);
    let now = Wrist {
        bend: was.bend.clamp(-WRIST, WRIST),
        side: was.side.clamp(-SIDEWAYS, SIDEWAYS),
        turn: was.turn.clamp(-TURN, TURN),
    };
    if was != now {
        let turn = arm.turned(&straight, now);
        let own = DQuat::from_axis_angle(along, FOREARM * now.turn);
        bones[fore] = then(&straight, &about(e, own));
        bones[hand] = Frame64::new(wrist - turn * w, turn);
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
