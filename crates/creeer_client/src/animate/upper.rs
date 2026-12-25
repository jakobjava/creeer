//! The body above the legs (G1.3g; measured in G1.4a): the arms swing against the legs as
//! measured, the trunk leans into its speed and its acceleration, the head keeps its eyes
//! level. Treading water, the arms scull. Turns are of each joint, in its parent's frame at
//! rest (+x turns a hanging limb back, a standing one forward).
//!
//! - **Walking arms** (Murray, Sepic and Barnard 1967, 30 men at 1.54 and 2.14 m/s): the
//!   shoulder furthest back (24°, 31° fast) at its own side's heel-strike and furthest forward
//!   (8°) at the other's, so the arm swings mostly behind the body; the elbow never straight,
//!   bending from 17° to 47° (15° to 55° fast) with the shoulder, just after it.
//! - **When, and what else moves** is recorded from a person (`recorded.rs`, ADR-0141): the
//!   shoulder, then the elbow, then the loose hand; the arm drifting out and the forearm in; the
//!   chest turning against the hips. (One sine for each joint in one plane, on a trunk that never
//!   turned, walked like a robot: the user, 2026-12-24.)
//! - **Running arms**: bent near 90° at the elbow (Yegian and Tucker 2019, "straight arm
//!   walking, bent arm running"), the swing of fast walking.
//! - **The lean**: 7.3° forward running at 3.4 m/s (Teng and Powers 2014, recreational runners'
//!   own), and setting off or speeding up at a, by atan(a/g), as the push on the ground must
//!   pass through the body's centre. Braking, the trunk stays upright: people brake by
//!   setting the foot ahead of the body and lowering it, hips and knees bent, the trunk upright
//!   or forward (Harper et al. 2022, a review of horizontal deceleration).

use super::leap::{self, Leap};
use super::recorded;
use super::skeleton::{BACK, ELBOW, NECK, SHOULDER, WRIST};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;
use std::f64::consts::TAU;

/// An arm's swing walking at a speed (degrees): the shoulder's furthest back and forward, and
/// the elbow's least and most bent.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Swing {
    back: f64,
    forward: f64,
    elbow: (f64, f64),
}

/// Murray, Sepic and Barnard (1967): free and fast walking.
const FREE: (f64, Swing) = (
    1.54,
    Swing {
        back: 24.0,
        forward: 8.0,
        elbow: (17.0, 47.0),
    },
);
const FAST: (f64, Swing) = (
    2.14,
    Swing {
        back: 31.0,
        forward: 8.0,
        elbow: (15.0, 55.0),
    },
);
/// Running: the elbow's bend about 90°, through fast walking's range either side (degrees).
const RUN_ELBOW: f64 = 90.0;
/// Jumping up, an arm leaving the ground, at the top and landing (degrees): ahead, out from the
/// side, the elbow's bend.
const ARMS_UP: [[f64; 3]; 3] = [[32.0, 22.0, 12.0], [8.0, 16.0, 12.0], [32.0, 40.0, 30.0]];
/// And the forearms turned in (rad), as arms hang.
const ARMS_IN: f64 = 0.45;
/// Running, the elbows are carried so far out from the sides (degrees).
const ELBOWS_OUT: f64 = 8.0;
/// The trunk's lean running (Teng and Powers 2014, at 3.4 m/s) (rad).
const RUN_LEAN: f64 = 7.3 * std::f64::consts::PI / 180.0;
/// Standard gravity (m/s²).
const G: f64 = 9.806_65;
/// The most the trunk leans (rad): a sprinter's start.
const MOST_LEAN: f64 = 0.6;

/// The elbow's bend in the model at rest (degrees): the forearm hangs about 14.5° forward of
/// the upper arm. Murray's and the running angles are the joint's own, so the turns drawn from
/// the model are less by it.
pub fn rest_elbow() -> f64 {
    let joints = bones::joints();
    let (shoulder, elbow, wrist) = (
        joints[SHOULDER[0]].2,
        joints[ELBOW[0]].2,
        joints[ELBOW[0] + 1].2,
    );
    // Forward of hanging straight down, in the elbow's plane (about x).
    let forward = |v: creeer_math::glam::DVec3| det::atan2(v.z, -v.y);
    (forward(wrist - elbow) - forward(elbow - shoulder)).to_degrees()
}

/// Walking at `speed`: Murray's two speeds, and between standing (the arms hanging, the elbows
/// at their least bend) and the free speed, a share of it.
fn walking(speed: f64) -> Swing {
    let (v0, a) = FREE;
    let (v1, b) = FAST;
    if speed <= v0 {
        let s = (speed / v0).max(0.0);
        return Swing {
            back: a.back * s,
            forward: a.forward * s,
            elbow: (a.elbow.0, a.elbow.0 + (a.elbow.1 - a.elbow.0) * s),
        };
    }
    let t = ((speed - v0) / (v1 - v0)).min(1.0);
    let mix = |x: f64, y: f64| x + (y - x) * t;
    Swing {
        back: mix(a.back, b.back),
        forward: mix(a.forward, b.forward),
        elbow: (mix(a.elbow.0, b.elbow.0), mix(a.elbow.1, b.elbow.1)),
    }
}

/// The swing at `speed`, `running` (0 to 1) of the way to a run.
fn swing_at(speed: f64, running: f64) -> Swing {
    let walk = walking(speed);
    let half = 0.5 * (FAST.1.elbow.1 - FAST.1.elbow.0);
    let run = Swing {
        back: FAST.1.back,
        forward: FAST.1.forward,
        elbow: (RUN_ELBOW - half, RUN_ELBOW + half),
    };
    let mix = |x: f64, y: f64| x + (y - x) * running;
    Swing {
        back: mix(walk.back, run.back),
        forward: mix(walk.forward, run.forward),
        elbow: (
            mix(walk.elbow.0, run.elbow.0),
            mix(walk.elbow.1, run.elbow.1),
        ),
    }
}

/// The trunk's lean (rad, forward positive) at `running` (0 to 1) of a run, accelerating at
/// `ahead` (m/s², along the way it faces).
pub fn lean(running: f64, ahead: f64) -> f64 {
    (RUN_LEAN * running + det::atan(ahead.max(0.0) / G)).min(MOST_LEAN)
}

/// The upper body's joint turns at `speed`, `running` (0 to 1, as the arms carry themselves),
/// `phase` through the stride (0: the right foot lands), the trunk leaning `lean` (the head kept
/// level, looking ahead) and turned `twist` to look aside (rad).
pub fn moving(
    turns: &mut [DQuat; 14],
    (speed, running): (f64, f64),
    phase: f64,
    lean: f64,
    twist: f64,
) {
    let s = swing_at(speed, running);
    // Setting off, all of it grows with the speed, as the swing does.
    let share = (speed / FREE.0).clamp(0.0, 1.0).max(running);
    let between = |least: f64, most: f64, at: f64| 0.5 * (least + most + (most - least) * at);
    for side in 0..2 {
        let arm = recorded::arm(side, phase, running);
        let shoulder = between(-s.back, s.forward, arm.swing);
        let elbow = between(s.elbow.0, s.elbow.1, arm.elbow);
        // Out from the body, and the forearm in towards its middle: mirrored on the left.
        let mirror = if side == 0 { 1.0 } else { -1.0 };
        let turn = |angle: f64| (share * angle).to_radians();
        turns[SHOULDER[side]] = DQuat::from_rotation_x(-shoulder.to_radians())
            * DQuat::from_rotation_z(-mirror * turn(arm.out + ELBOWS_OUT * running))
            * DQuat::from_rotation_y(mirror * turn(arm.inward));
        turns[ELBOW[side]] = DQuat::from_rotation_x(-(elbow - rest_elbow()).to_radians());
        turns[WRIST[side]] = DQuat::from_rotation_x(-turn(arm.wrist));
    }
    // (Turned aside already to look, the back has that much less left to turn walking.)
    let left = (1.0 - twist.abs() / super::facing::twist_most(BACK)).max(0.0);
    let [turned, leant] = recorded::chest(phase, running).map(|a| (share * a).to_radians());
    turns[BACK] = DQuat::from_scaled_axis(DVec3::new(0.0, left * turned, leant));
    turns[NECK] = turns[BACK].inverse() * DQuat::from_rotation_x(-lean);
}

/// Standing: the arms hanging, the elbows a little bent (walking's least bend), leaning `lean`.
pub fn standing(turns: &mut [DQuat; 14], lean: f64) {
    for side in 0..2 {
        turns[SHOULDER[side]] = DQuat::IDENTITY;
        turns[ELBOW[side]] = DQuat::from_rotation_x(-(FREE.1.elbow.0 - rest_elbow()).to_radians());
    }
    turns[NECK] = DQuat::from_rotation_x(-lean);
}

/// Treading water, `time` seconds in: the arms out and sculling, forearms forward.
pub fn treading(turns: &mut [DQuat; 14], time: f64) {
    let scull = det::sin(TAU * 0.8 * time);
    for side in 0..2 {
        // Out from the body (about z, outward on each side), sweeping forward and back.
        let out = if side == 0 { -1.1 } else { 1.1 };
        turns[SHOULDER[side]] = DQuat::from_rotation_z(out) * DQuat::from_rotation_y(0.4 * scull);
        turns[ELBOW[side]] = DQuat::from_rotation_x(-0.6);
    }
    turns[BACK] = DQuat::IDENTITY;
    turns[NECK] = DQuat::IDENTITY;
}

/// In the air: jumping up, the arms swung ahead by the push and coming down out from the sides for
/// balance; jumping on, the stride's (`moving`), as far as `leap` is one.
pub(super) fn airborne(
    turns: &mut [DQuat; 14],
    leap: &Leap,
    pace: (f64, f64),
    lean: f64,
    twist: f64,
) {
    moving(turns, pace, leap.phase(), lean, twist);
    let u = leap.through();
    let [ahead, out, elbow] = ARMS_UP.map(|over| leap::through(over, u).to_radians());
    for side in 0..2 {
        let mirror = if side == 0 { 1.0 } else { -1.0 };
        let up = [
            DQuat::from_rotation_x(-ahead)
                * DQuat::from_rotation_z(-mirror * out)
                * DQuat::from_rotation_y(mirror * ARMS_IN),
            DQuat::from_rotation_x(-(elbow - rest_elbow().to_radians())),
        ];
        for (joint, up) in [SHOULDER[side], ELBOW[side]].into_iter().zip(up) {
            turns[joint] = up.slerp(turns[joint], leap.split);
        }
    }
}

/// The right arm swinging a tool, `progress` through it (G1.4e), aimed `pitch` rad above
/// level at its target (the locked aim's elevation from the shoulders, 0 for none): from its
/// pose as it is raised overhead (−1 to 0), struck down in front (0 to 1: the shoulder from
/// 150° forward to 30°, the elbow straightening), and back to its pose (1 to 2). The pitch
/// turns the whole arc: aimed high the struck pose ends higher, aimed low lower (the elbow
/// half as much, its forearm following the upper arm's way only in part).
pub fn swing(turns: &mut [DQuat; 14], progress: f64, pitch: f64) {
    let pitch = pitch.clamp(-0.8, 0.8);
    let at = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        [
            DQuat::from_rotation_x(-(2.6 - 2.1 * x + pitch)),
            DQuat::from_rotation_x(-(1.2 - 1.0 * x + 0.5 * pitch)),
        ]
    };
    let (target, share) = match progress {
        p if p < 0.0 => (at(0.0), 1.0 + p),
        p if p <= 1.0 => (at(p), 1.0),
        p => (at(1.0), 2.0 - p),
    };
    // Into the swing and out of it smoothly.
    let s = share.clamp(0.0, 1.0);
    let s = s * s * (3.0 - 2.0 * s);
    for (joint, turn) in [SHOULDER[0], ELBOW[0]].into_iter().zip(target) {
        turns[joint] = turns[joint].slerp(turn, s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walking_arms_swing_as_measured() {
        let s = walking(1.54);
        assert_eq!((s.back, s.forward, s.elbow), (24.0, 8.0, (17.0, 47.0)));
        // Standing: hanging, the elbows at their least bend.
        assert_eq!(
            walking(0.0),
            Swing {
                back: 0.0,
                forward: 0.0,
                elbow: (17.0, 17.0)
            }
        );
        // Running: the elbow about a right angle.
        let run = swing_at(3.5, 1.0);
        assert!((0.5 * (run.elbow.0 + run.elbow.1) - 90.0).abs() < 1e-9);
        // The model's own elbow at rest, which the drawn turns leave out: 14.5°, the forearm
        // 16.1° forward of hanging, the upper arm 1.7°.
        assert!((rest_elbow() - 14.47).abs() < 0.01, "{}", rest_elbow());
    }

    #[test]
    fn the_trunk_leans_into_a_run_and_its_acceleration() {
        assert!((lean(1.0, 0.0) - RUN_LEAN).abs() < 1e-12);
        assert!(lean(0.0, 0.0).abs() < 1e-12);
        // Braking stays upright; a hard start leans far forward, as far as the cap.
        assert!(lean(0.0, -3.0).abs() < 1e-12 && (lean(1.0, -3.0) - RUN_LEAN).abs() < 1e-12);
        assert!((lean(1.0, 40.0) - MOST_LEAN).abs() < 1e-12);
    }
}
