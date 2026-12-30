//! A file drawn over what stands in a vice (ADR-0151): its handle in line with it in the fist, the
//! arm behind it, all along a stroke and however it is rolled (ADR-0158).

use super::super::anatomy::readings;
use super::super::hands::Hold;
use super::{Work, at_work, engineer};
use crate::work_view::gripped;
use creeer_math::det::{atan2, sin_cos};
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// The work before a body that faces +z, its right at -x: where it stands to a vice's
/// (`work_standing.rs`); how high it may be; and the eyes from it, half a radian round to a side.
const BEFORE: DVec3 = DVec3::new(-0.18, 0.0, 0.62);
/// The same as they step up to it with a file (`work_stance.rs`: from the hand), and the eyes there.
const NEARER: DVec3 = DVec3::new(-0.13, 0.0, 0.29 + HANDLE.0);
const EYES_NEARER: (f64, f64, f64) = (0.27, 0.20, 0.5);
const HIGH: [f64; 3] = [0.96, 1.02, 1.08];
const EYES: (f64, f64, f64) = (0.33, 0.28, 0.5);
/// From the middle of the shipped file's teeth to the hand on its handle, and up (m); how far it
/// goes from its middle either way.
const HANDLE: (f64, f64) = (0.155, 0.0075);
const GOES: f64 = 0.084;
const RADIUS: f64 = 0.0135;

type Stood = (DVec3, (f64, f64, f64));

fn filing((before, eyes): Stood, high: f64, gone: f64, leant: f64) -> Work {
    let (right, up, facing) = (DVec3::NEG_X, DVec3::Y, DVec3::Z);
    let watched = before + up * high;
    let (s, c) = sin_cos(leant);
    let into = right * s - up * c;
    let turn = DQuat::from_mat3(&DMat3::from_cols(facing, into, facing.cross(into)));
    let at = watched + facing * (gone - HANDLE.0) - into * HANDLE.1;
    let (left, over) = sin_cos(eyes.2);
    let eyes = watched + (up * over - right * left) * eyes.0 - facing * eyes.1;
    let arm = at - (eyes + right * 0.25);
    Work {
        slant: true,
        round: atan2(arm.dot(turn * DVec3::Z), arm.dot(turn * DVec3::Y)),
        leans: Some((eyes, 1.0)),
        ..gripped(at, turn, RADIUS)
    }
}

#[test]
fn filing_no_joint_of_an_arm_goes_past_a_persons() {
    no_joint_goes_past((BEFORE, EYES));
}

/// (The wrist was at the end of its range for as long as they filed from farther off.)
#[test]
fn filing_as_they_step_up_to_it_no_joint_goes_past_a_persons() {
    no_joint_goes_past((NEARER, EYES_NEARER));
}

fn no_joint_goes_past(stood: Stood) {
    let mut faults = Vec::new();
    let mut worst = 0.0_f64;
    for high in HIGH {
        for leant in (-8..8).map(|k| f64::from(k) * std::f64::consts::FRAC_PI_8) {
            for gone in [-GOES, 0.0, GOES] {
                let work = filing(stood, high, gone, leant);
                let bones = at_work(work);
                let place = format!("{high} m high, {gone} m along, leant {leant}");
                for r in readings(&bones) {
                    let arm = ["elbow", "forearm turned", "wrist bent", "wrist sideways"];
                    let past = r.past().to_degrees();
                    if arm.contains(&r.joint) && past > 1.0 {
                        faults.push(format!("{place}: {} {past:.0} past", r.joint));
                    }
                }
                let rest = engineer().shapes()[0].rest(Hold::Slant(work.radius));
                let off = ((bones[5] * rest).position - work.grip.position).length();
                worst = worst.max(off);
                if off > 5e-3 {
                    faults.push(format!("{place}: the hand {off:.3} m off"));
                }
            }
        }
    }
    println!("the hand {:.1} mm off its handle at most", 1e3 * worst);
    assert!(faults.is_empty(), "{faults:#?}");
}
