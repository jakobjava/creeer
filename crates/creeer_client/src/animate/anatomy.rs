//! A person's ranges of motion, and how a drawn body stands against them (ADR-0128): each
//! joint's angles read off its bones, so any pose no person could take is found by its joint
//! and by how much, whatever drew it (the user, 2026-12-23: "define the range of motion of a
//! human and then every weird behaviour could easily be detected").
//!
//! Measured passive ranges, men of 20 to 44: Soucie and others 2011 (CDC, 674 people): hip
//! flexion 130°, extension 17°, knee 138°, ankle 13° up and 55° down, shoulder flexion 169°,
//! elbow 145°, forearm 77° palm down and 85° palm up. What they did not measure, by Luttgens and
//! Hamilton 1997: shoulder extension 50° and adduction 50°, wrist 60° each way, 20° and 30°
//! sideways, hip abduction 40° and adduction 20°, the neck 60°, 75°, 45° and 80°, the trunk 50°,
//! 25°, 25° and 30°. (Hip adduction 28°, 5° either way: Roaas and Andersson 1982.) Joints under the
//! body's weight go further than a therapist turns them: a knee knelt on, folded calf to thigh,
//! 155°; an ankle lunged over, past 45° up, less than 36° counted stiff (Bennell and others 1998's
//! lunge).

use super::skeleton::{ANKLE, BACK, ELBOW, HIP, KNEE, NECK, SHOULDER, bend_and_turn};
use creeer_math::Frame64;
use creeer_math::det::{acos, asin, atan2};
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// One of a joint's angles (rad), and the least and most a person's is.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub joint: &'static str,
    pub side: Option<usize>,
    pub angle: f64,
    pub range: (f64, f64),
}

impl Reading {
    /// How far past the range it is (rad; 0 within it).
    pub fn past(&self) -> f64 {
        (self.angle - self.range.1)
            .max(self.range.0 - self.angle)
            .max(0.0)
    }
}

fn deg(lo: f64, hi: f64) -> (f64, f64) {
    (lo.to_radians(), hi.to_radians())
}

/// A hinge's bend from straight (rad), the bones either side of it along `a` and `b`: less than
/// nothing bent the wrong way about its axis `x`.
fn hinge(a: DVec3, b: DVec3, x: DVec3) -> f64 {
    let bend = acos(a.normalize().dot(b.normalize()).clamp(-1.0, 1.0));
    if a.cross(b).dot(x) < 0.0 { -bend } else { bend }
}

/// Every joint of the drawn `bones` (`bones::SEGMENT_NAMES`' order), read.
pub fn readings(bones: &[Frame64]) -> Vec<Reading> {
    let joints = bones::joints();
    let mut out = Vec::with_capacity(40);
    let mut read = |joint, side, angle, range| {
        out.push(Reading {
            joint,
            side,
            angle,
            range,
        });
    };
    let between = |parent: usize, child: usize| {
        (bones[parent].rotation.inverse() * bones[child].rotation).normalize()
    };
    for (j, names, most) in [
        (
            BACK,
            ["back bent", "back sideways", "back turned"],
            [deg(-25.0, 50.0), deg(-25.0, 25.0), deg(-31.0, 31.0)],
        ),
        (
            NECK,
            ["neck bent", "neck sideways", "neck turned"],
            [deg(-75.0, 60.0), deg(-45.0, 45.0), deg(-80.0, 80.0)],
        ),
    ] {
        let (child, parent, _) = joints[j];
        let (bend, turn) = bend_and_turn(between(parent, child), DVec3::Y);
        for (name, angle, range) in [
            (names[0], bend.x, most[0]),
            (names[1], bend.z, most[1]),
            (names[2], turn, most[2]),
        ] {
            read(name, None, angle, range);
        }
    }
    for s in 0..2 {
        let side = Some(s);
        let out_of = if s == 0 { DVec3::NEG_X } else { DVec3::X };
        let [shoulder, elbow, wrist] = [
            joints[SHOULDER[s]].2,
            joints[ELBOW[s]].2,
            joints[ELBOW[s] + 1].2,
        ];
        let (upper, fore, hand) = (
            joints[SHOULDER[s]].0,
            joints[ELBOW[s]].0,
            joints[ELBOW[s] + 1].0,
        );
        // The upper arm's way as the trunk sees it: raised, behind and across.
        let rel = between(1, upper);
        let hangs = (elbow - shoulder).normalize();
        let way = rel * hangs;
        let raised = acos((-way.y).clamp(-1.0, 1.0));
        read("arm raised", side, raised, deg(0.0, 172.0));
        // (50° behind hanging, 40° out level, hardly at all overhead.)
        let behind =
            50.0 - 10.0 * (raised / 1.57).min(1.0) - 30.0 * ((raised - 1.57) / 1.4).max(0.0);
        read(
            "arm behind",
            side,
            asin((-way.z).clamp(-1.0, 1.0)),
            deg(-90.0, behind),
        );
        let across = if way.z < 0.0 && way.y < 0.0 {
            25.0
        } else {
            50.0
        };
        read(
            "arm across",
            side,
            asin((-way.dot(out_of)).clamp(-1.0, 1.0)),
            deg(-90.0, across),
        );
        // The elbow, a hinge about the upper arm's x, forward.
        let e = bones[upper].transform_point(elbow);
        let (a, b) = (
            e - bones[upper].transform_point(shoulder),
            bones[hand].transform_point(wrist) - e,
        );
        let x = bones[upper].rotation * DVec3::NEG_X;
        read("elbow", side, hinge(a, b, x), deg(-12.0, 150.0));
        // The forearm turned about itself, and the wrist bent where that has carried it.
        let along = (wrist - elbow).normalize();
        let flex = DQuat::from_rotation_arc(
            (bones[upper].rotation * along).normalize(),
            (bones[fore].rotation * along).normalize(),
        );
        let straight = (flex * bones[upper].rotation).normalize();
        let (bend, turn) = bend_and_turn(straight.inverse() * bones[hand].rotation, along);
        let across = DVec3::Z.reject_from(along).normalize();
        read("forearm turned", side, turn, deg(-87.0, 87.0));
        read("wrist bent", side, bend.dot(across), deg(-72.0, 72.0));
        read(
            "wrist sideways",
            side,
            bend.dot(along.cross(across)),
            deg(-32.0, 32.0),
        );
        // The thigh as the pelvis sees it, the knee and the ankle.
        let [hip, knee, ankle] = [joints[HIP[s]].2, joints[KNEE[s]].2, joints[ANKLE[s]].2];
        let (thigh, shank, foot) = (joints[HIP[s]].0, joints[KNEE[s]].0, joints[ANKLE[s]].0);
        let way = between(0, thigh) * (knee - hip).normalize();
        read("hip bent", side, atan2(way.z, -way.y), deg(-32.0, 132.0));
        read(
            "hip aside",
            side,
            asin(way.dot(out_of).clamp(-1.0, 1.0)),
            deg(-34.0, 45.0),
        );
        let k = bones[thigh].transform_point(knee);
        let (a, b) = (
            k - bones[thigh].transform_point(hip),
            bones[shank].transform_point(ankle) - k,
        );
        let x = bones[thigh].rotation * DVec3::X;
        read("knee", side, hinge(a, b, x), deg(-12.0, 157.0));
        let (bend, _) = bend_and_turn(between(shank, foot), DVec3::Y);
        read("ankle", side, bend.x, deg(-48.0, 62.0));
    }
    out
}
