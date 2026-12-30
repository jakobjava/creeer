//! No joint of an arm goes faster than a person's. Where an arm is, is told by what it does (it hangs
//! and swings, carries, works, puts down); from one of these to the next it may be told anywhere, and
//! then it goes there as an arm does. (It was there within a few frames: the elbow straightened and
//! bent again at 1700 degrees a second as a tool was taken up; measured 2026-12-30.)

use super::skeleton::{ELBOW, SHOULDER, about, then};
use super::winding::Shoulder;
use creeer_math::Frame64;
use creeer_math::glam::DQuat;
use creeer_sim::character::bones;

/// The fastest a joint of an arm turns (rad/s: 690 degrees a second; reaching quickly, a shoulder and
/// an elbow peak at 200-450, a wrist and forearm at twice that. Slower than this, the hand lagged 5 cm
/// behind a saw being laid down).
const FASTEST: f64 = 12.0;
/// Halfway between two places a shoulder goes to may be one it does not: then it goes so much further
/// at once, so many times over.
const PAST_IT: (f64, u32) = (1.2, 3);

/// How the joints of both arms are turned, each on the bone before it: shoulder, elbow, wrist.
type Arms = [[DQuat; 3]; 2];

/// How the joints of both arms of `bones` are turned, each on the bone before it.
pub(super) fn joints(bones: &[Frame64]) -> Arms {
    [[3, 4, 5], [9, 10, 11]].map(|segments| {
        let mut parent = bones[1].rotation;
        segments.map(|k| {
            let turn = (parent.inverse() * bones[k].rotation).normalize();
            parent = bones[k].rotation;
            turn
        })
    })
}

/// Both arms of `bones` as far on their way from where their joints were (`was`) as arms go in `dt`:
/// the joints of one arm all as much of their way, so that the hand goes there straight.
pub(super) fn no_faster(bones: &mut [Frame64], was: &Arms, dt: f64) {
    let at = bones::joints();
    let now = joints(bones);
    for side in 0..2 {
        let most = (0..3)
            .map(|k| was[side][k].angle_between(now[side][k]))
            .fold(0.0, f64::max);
        if most <= FASTEST * dt {
            continue;
        }
        let mut share = FASTEST * dt / most;
        for _ in 0..PAST_IT.1 {
            let upper = bones[1].rotation * was[side][0].slerp(now[side][0], share);
            if share >= 1.0 || Shoulder::of(side, bones[1].rotation, upper).past() <= 0.0 {
                break;
            }
            share = (share * PAST_IT.0).min(1.0);
        }
        // (Its shoulder stays where it is: leaning in to work, that comes along further than the trunk
        // is drawn.)
        let shoulder = at[SHOULDER[side]].2;
        let there = bones[[3, 9][side]].transform_point(shoulder);
        let turn = bones[1].rotation;
        let mut parent = Frame64::new(there - turn * shoulder, turn);
        for k in 0..3 {
            let joint = [SHOULDER[side], ELBOW[side], ELBOW[side] + 1][k];
            let turn: DQuat = was[side][k].slerp(now[side][k], share).normalize();
            parent = then(&parent, &about(at[joint].2, turn));
            bones[[[3, 4, 5], [9, 10, 11]][side][k]] = parent;
        }
    }
}

#[cfg(test)]
#[path = "rushing_tests.rs"]
mod tests;
