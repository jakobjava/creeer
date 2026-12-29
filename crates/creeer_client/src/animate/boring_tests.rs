//! A brace turned by hand (ADR-0157): the right hand goes round with its handle, the left lies on its
//! pad, before what stands in a vice and over what lies on a bench.

use super::super::anatomy::readings;
use super::super::hands::Hold;
use super::{Work, at_work, engineer};
use crate::work_view::gripped;
use creeer_math::det::{atan2, sin_cos};
use creeer_math::glam::{DMat3, DQuat, DVec3};
use std::f64::consts::TAU;

/// The shipped brace: how far its handle is off its axis, behind its tip, and the pad (m).
const THROW: f64 = 0.11;
const HANDLE: f64 = 0.29;
const PAD: f64 = 0.437;
const RADIUS: f64 = 0.0155;

/// The crank turned `angle` from the top to the right; the bit `into` the wood at `at`, `out` the top
/// of its round; the eyes there.
fn boring(at: DVec3, (into, out): (DVec3, DVec3), eyes: DVec3, angle: f64) -> Work {
    // (The body faces +z, its right at -x.)
    let right = out.cross(-into);
    let (s, c) = sin_cos(angle);
    let off = out * c + right * s;
    // (Along its handle to the bit, and away from its axis: `At::cranked`.)
    let turn = DQuat::from_mat3(&DMat3::from_cols(into, -off, into.cross(-off)));
    let grip = at - into * HANDLE + off * THROW;
    let arm = at - into * (0.5 * PAD) - (eyes + DVec3::NEG_X * 0.25);
    let fingers = (right * 0.8 + out * 0.6).normalize();
    Work {
        slant: true,
        round: atan2(arm.dot(turn * DVec3::Z), arm.dot(turn * DVec3::Y)),
        leans: Some((eyes, 1.0)),
        rests: Some((at - into * PAD, -into, fingers)),
        ..gripped(grip, turn, RADIUS)
    }
}

#[test]
fn boring_no_joint_of_an_arm_goes_past_a_persons() {
    let upright = |high: f64| {
        let at = DVec3::new(0.06, high, 0.62);
        let eyes = at + DVec3::new(0.17, 0.38, -0.34);
        (at, (DVec3::Z, DVec3::Y), eyes)
    };
    let lying = |high: f64| {
        let at = DVec3::new(0.06, high, 0.62);
        let eyes = at + DVec3::new(0.10, 0.38, -0.22);
        (at, (DVec3::NEG_Y, DVec3::Z), eyes)
    };
    let mut faults = Vec::new();
    for (at, ways, eyes) in [upright(0.96), upright(1.08), lying(0.92)] {
        for k in 0..12 {
            let work = boring(at, ways, eyes, f64::from(k) * TAU / 12.0);
            let bones = at_work(work);
            let place = format!("into {} at {} m, {k}/12 round", ways.0, at.y);
            let hidden = super::hidden(&bones, (at, eyes), 0.12);
            if hidden > 0.02 {
                faults.push(format!("{place}: {hidden:.2} of the work behind a sleeve"));
            }
            for r in readings(&bones) {
                let arm = ["elbow", "forearm turned", "wrist bent", "wrist sideways"];
                let past = r.past().to_degrees();
                if arm.contains(&r.joint) && past > 1.0 {
                    faults.push(format!("{place}: {} {past:.0} past", r.joint));
                }
            }
            let rest = engineer().shapes()[0].rest(Hold::Slant(work.radius));
            let off = ((bones[5] * rest).position - work.grip.position).length();
            // (A few millimetres along the handle at the far left of the round.)
            if off > 8e-3 {
                faults.push(format!("{place}: the hand {off:.3} m off"));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}
