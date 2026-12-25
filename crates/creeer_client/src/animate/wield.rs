//! What is struck with, swung in the hand (ADR-0128): a stone (anything without a haft held in
//! one hand) goes with the arm that swings it, from where it is carried, up, down on what it
//! strikes and back; and stooped over what the free hand holds down, it waits above it, ready.
//! (The server keeps it where it is carried: drawn there, kneeling down to a stone wrung the arm
//! up behind the back to it: the user, 2026-12-23.)
//!
//! The arm leads with the hand in line behind it, the wrist cocked back as it is raised and
//! straight at the blow, as knappers strike (Williams and others 2010; Macchi and others 2021).

use super::State;
use super::arms::{Arm, Bent, FOREARM, Reached, arm_reach};
use super::grasp::{Load, Shape};
use super::holding::blend_arm;
use super::skeleton::{SHOULDER, about, then, trunk_turn};
use super::wrist::{TURN, Wrist, eased, within_range};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// How far back along its stroke it is raised (m), and the share of that it waits at.
const RAISED: f64 = 0.30;
const READY: f64 = 0.6;
/// How far back the wrist is cocked, raised, and how far towards the palm at the blow (rad): the
/// stone comes before the knuckles.
const COCKED: f64 = 0.45;
const STRUCK: f64 = -0.45;
/// What is struck this far above the feet or lower is stooped to (m: the knee's height and half).
const LOW: f64 = 0.7;
/// The share of the striking arm's reach it strikes at easily, stooped to it: the elbow bent.
pub(super) const STRIKES_AT: f64 = 0.76;
/// How far out from where it hangs the elbow is, swinging (rad).
const ELBOW_OUT: f64 = 0.7;
/// The least and the most of the arm's reach the hand is from the shoulder (its shares).
const NEAR: f64 = 0.42;
const FAR: f64 = 0.96;
/// How long the body takes to straighten up from a blow (s).
const STRAIGHTENS: f64 = 0.5;
/// The hand that strikes (the right).
const STRIKES: usize = 0;

/// What is swung: where it strikes, and where the thing is drawn, swung.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Wield {
    pub aim: Option<DVec3>,
    pub drawn: Option<(u32, Frame64)>,
    /// How far what it carries goes with the bent trunk (0 to 1).
    along: f64,
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The way a blow at `aim` comes, from a shoulder at `from`: out from it, and down unless what
/// it strikes is above.
fn stroke(from: DVec3, aim: DVec3, up: DVec3) -> DVec3 {
    let way = (aim - from).normalize_or(-up);
    (way - up * 0.9 * (1.0 - way.dot(up).max(0.0))).normalize_or(-up)
}

impl State {
    /// How far into its swing the arm is drawn swung (0 as it carries, 1 all the way).
    pub(super) fn swinging(&self) -> f64 {
        self.swing.map_or(0.0, |p| {
            if p < 0.0 {
                smooth(1.0 + p)
            } else if p <= 1.0 {
                1.0
            } else {
                smooth(2.0 - p)
            }
        })
    }

    /// Whether what it holds is swung in the hand.
    fn wields(&self) -> bool {
        self.holding && self.held.as_ref().is_some_and(|l| l.one_hand)
    }

    /// Whether what is struck at `aim` is low enough to stoop to.
    pub(super) fn strikes_low(&self, aim: DVec3, up: DVec3) -> bool {
        (aim - self.centre).dot(up) + creeer_sim::character::heights().0 < LOW
    }

    /// What the striking hand must come to, bending to it (the point struck, or the top of what
    /// the free hand holds for it), if it strikes.
    pub(super) fn strikes_at(&self, up: DVec3) -> Option<DVec3> {
        if !self.wields() {
            return None;
        }
        let aimed = self.wield.aim.filter(|_| self.swing.is_some());
        aimed.or_else(|| {
            self.steady
                .top(up)
                .filter(|_| self.steady.at_work().is_some())
        })
    }

    /// Whether its hand works with what it holds, swinging it or waiting over something.
    pub(super) fn bends_to_work(&self) -> bool {
        self.wields() && (self.swing.is_some() || self.steady.reaching() > 0.0)
    }

    /// How far it is bent to work with it (0 to 1).
    fn works(&self) -> f64 {
        (3.0 * self.swinging().max(self.steady.reaching())).min(1.0)
    }

    /// `load` as carried by the drawn `torso`: bent to its work the body takes it along (the
    /// server keeps it where it hangs standing).
    pub(super) fn with_trunk(
        &self,
        mut load: Load,
        torso: &Frame64,
        (up, forward): (DVec3, DVec3),
    ) -> Load {
        let along = smooth(self.wield.along.max(self.works()));
        if along > 0.0 && load.one_hand {
            let feet = self.centre - up * creeer_sim::character::heights().0;
            let upright = Frame64::new(feet, trunk_turn(up, forward, self.twist[0]));
            let to = *torso * upright.inverse() * load.frame;
            load.frame = Frame64::new(
                load.frame.position.lerp(to.position, along),
                load.frame.rotation.slerp(to.rotation, along).normalize(),
            );
        }
        load
    }

    /// The striking arm of the drawn `bones`, swung with what it holds, and where that is then.
    pub(super) fn wield_out(
        &mut self,
        mut bones: Vec<Frame64>,
        (up, forward): (DVec3, DVec3),
        dt: f64,
    ) -> Vec<Frame64> {
        self.wield.drawn = None;
        // (Until the body is straight again.)
        self.wield.along = (self.wield.along - dt / STRAIGHTENS).max(self.works());
        let steady = smooth(self.steady.reaching());
        let share = self.swinging().max(steady);
        let (Some(load), Some(grasp)) = (&self.held, self.grasps[STRIKES]) else {
            return bones;
        };
        if share <= 0.0 || !self.wields() {
            return bones;
        }
        let torso = bones[1];
        let shoulder = torso.transform_point(bones::joints()[SHOULDER[STRIKES]].2);
        let rest = self.hands[STRIKES].rest(grasp.hold);
        let reach = arm_reach(STRIKES, rest);
        // What it strikes: what was aimed at, else what the free hand holds, else before it.
        let ahead = || {
            let (s, c) = creeer_math::det::sin_cos(self.swing_pitch.clamp(-1.2, 1.2));
            shoulder + (forward * c + up * s) * (0.8 * reach)
        };
        let aim = (self.wield.aim)
            .or_else(|| self.steady.top(up))
            .unwrap_or_else(ahead);
        let along = stroke(shoulder, aim, up);
        let right = -up.cross(forward).normalize_or(DVec3::X);
        // Over the ground close to the body, the palm down and in; standing, a longer stroke from
        // beside the head.
        let low = self.strikes_low(aim, up);
        let (long, wide) = if low {
            (RAISED, 0.03)
        } else {
            (1.3 * RAISED, 0.14)
        };
        // (Upwards, from lower down: not over the head.)
        let long = long * (1.0 - along.dot(up).max(0.0));
        let palm_to = (along - right * 0.5 - forward * 0.3).normalize_or(along);
        let within = |p: DVec3| {
            let to = p - shoulder;
            let far = to.length().max(1e-6);
            shoulder + to * (far.clamp(NEAR * reach, FAR * reach) / far)
        };
        let arm = |at: DVec3, to: DVec3, cock: f64, swivel: f64| {
            Reached {
                side: STRIKES,
                torso: &torso,
                rest,
                held: Frame64::from_position(at),
                up,
                forward,
            }
            .swung(to, cock, swivel)
        };
        // Where the hand holds it at the blow: its foremost part along the stroke on what it
        // strikes, turned as the hand turns it there.
        let shape = Shape::of(load);
        let mut struck = aim - along * load.half.max_element();
        for _ in 0..8 {
            let hand = arm(within(struck), palm_to, STRUCK, ELBOW_OUT).bones[2].rotation;
            let turn = hand * rest.rotation * grasp.frame.rotation.inverse();
            let way = turn.inverse() * along;
            let on = way * shape.support(way);
            let off = on + (load.centre - way * load.centre.dot(way)) - grasp.frame.position;
            let next = aim - turn * off;
            struck = struck.lerp(next, 0.5);
        }
        let struck = within(struck);
        let raised = within(struck - along * long + right * wide);
        let ready = struck.lerp(raised, READY);
        // From where the arm carries it (and back there), the hand along its way: the two arms
        // blended joint by joint instead, half a turn apart, the arm snapped round in a frame.
        let carries = bones[5] * rest;
        let palm = bones[5].rotation * self.hands[STRIKES].palm;
        let waits = carries.position.lerp(ready, steady);
        let p = self.swing.unwrap_or(-1.0);
        // (Round the shoulder, not straight past close to it: the elbow whipped round there.)
        let round = |a: DVec3, b: DVec3, s: f64| {
            let (a, b) = (a - shoulder, b - shoulder);
            let far = a.length() + (b.length() - a.length()) * s;
            let (a, b) = (a.normalize_or(-up), b.normalize_or(-up));
            let turn = DQuat::from_rotation_arc(a, b);
            shoulder + DQuat::IDENTITY.slerp(turn, s) * a * far
        };
        let (at, cock) = if p < 0.0 {
            let s = smooth(1.0 + p);
            (round(waits, raised, s), COCKED * s)
        } else if p <= 1.0 {
            (round(raised, struck, p), COCKED + (STRUCK - COCKED) * p)
        } else {
            let s = smooth(p - 1.0);
            (round(struck, waits, s), STRUCK * (1.0 - s))
        };
        // (Turned round from the one to the other: halfway between two opposite ways it flipped.)
        let round = DQuat::from_rotation_arc(palm.normalize_or(palm_to), palm_to);
        let faces = DQuat::IDENTITY.slerp(round, share) * palm.normalize_or(palm_to);
        let carried = self.swivels[STRIKES].map_or(ELBOW_OUT, |b| b.swivel);
        let arm = arm(at, faces, cock, ELBOW_OUT * share + (1.0 - share) * carried);
        blend_arm(&mut bones, STRIKES, &arm.bones, smooth(2.0 * share));
        within_range(&mut bones, STRIKES, rest);
        // The thing where the hand has it (from where it is carried, as the arm leaves there).
        let held = bones[5] * rest * grasp.frame.inverse();
        let s = smooth(4.0 * share);
        let frame = Frame64::new(
            load.frame.position.lerp(held.position, s),
            load.frame.rotation.slerp(held.rotation, s).normalize(),
        );
        self.wield.drawn = Some((load.id, frame));
        bones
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
            turn = eased(want, 0.9 * TURN);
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
            at: Bent::default(),
        }
    }
}
