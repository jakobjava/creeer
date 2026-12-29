//! Hands at work with a short blade close to the eyes (ADR-0132): the arms come from shoulders
//! that lean in too, stay within a person's range, and leave the cut in plain sight.

use super::anatomy::readings;
use super::arms::tests::{DT, Flat, KEY, centre, engineer};
use super::hands::Hold;
use super::skeleton::{ELBOW, SHOULDER};
use super::{Animator, Body, Work};
use crate::work_view::{EYES_PALM, EYES_POINT, STILL, gripped, point_turn, round_in_hand, rubbing};
use creeer_math::Frame64;
use creeer_math::det::{atan2, sin_cos};
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::character::bones;

/// Where the work is before the body (which faces +z, its right at -x), and the eyes from it
/// (`work_view.rs`'s for a pushed blade).
const WORK: DVec3 = DVec3::new(-0.14, 0.92, 0.45);
const EYES: DVec3 = DVec3::new(0.08, 0.32, -0.20);
/// From the blade's middle to the hand on its handle, and a sleeve's half thickness (m).
const HANDLE: f64 = 0.12;
const SLEEVE: f64 = 0.055;

/// The hands at work on a level face, the handle `round` from the player's right toward them,
/// the eyes leant all the way in, or (`leans` not) the body left standing, the handle square in
/// the fist (as it all was before ADR-0132 and ADR-0138).
fn work(round: f64, leans: bool) -> Work {
    let (sin, cos) = sin_cos(round);
    let handle = DVec3::new(-cos, 0.0, -sin);
    let at = WORK + handle * HANDLE;
    let eyes = WORK + EYES;
    // The blade from the handle along x, the edge along y, as `work_view::gripped`'s hand.
    let (along, edge) = (-handle, handle.cross(DVec3::Y));
    let tool = DMat3::from_cols(along, edge, along.cross(edge));
    let hand = DMat3::from_cols(DVec3::Z, DVec3::X, DVec3::Y);
    let arm = at - (eyes + DVec3::NEG_X * 0.25);
    Work {
        grip: Frame64::new(at, DQuat::from_mat3(&(tool * hand)).normalize()),
        radius: 0.012,
        pinched: None,
        slant: leans,
        round: atan2(arm.dot(along.cross(edge)), arm.dot(edge)),
        twist: 0.0,
        bound: None,
        comes: None,
        hangs: None,
        down: 0.0,
        taken: None,
        shifts: None,
        leans: leans.then_some((eyes, 1.0)),
        flat: None,
        rests: Some((
            WORK + DVec3::new(0.15, 0.0, -0.02),
            DVec3::Y,
            DVec3::new(-0.6, 0.0, 0.8),
        )),
    }
}

/// The bones a second into that work.
fn at_work(work: Work) -> Vec<Frame64> {
    let mut animator = Animator::default();
    animator.set_hands(engineer());
    let body = Body::Standing(centre(), DQuat::IDENTITY);
    let mut bones = animator.bones(KEY, &body, DT, &Flat);
    for _ in 0..60 {
        animator.works(KEY, Some(work));
        bones = animator.bones(KEY, &body, DT, &Flat);
    }
    bones
}

/// How much of the picture within `wide` (rad) of the work the sleeves hide from the eyes (0 to
/// 1).
fn hidden(bones: &[Frame64], (work, eyes): (DVec3, DVec3), wide: f64) -> f64 {
    let joints = bones::joints();
    let sleeves: Vec<DVec3> = (0..2)
        .flat_map(|s| {
            let ((up, _, shoulder), (fore, ..)) = (joints[SHOULDER[s]], joints[ELBOW[s]]);
            let ends = [
                bones[up].transform_point(shoulder),
                bones[fore].transform_point(joints[ELBOW[s]].2),
                bones[fore].transform_point(joints[ELBOW[s] + 1].2),
            ];
            (0..=40).map(move |k| {
                let t = f64::from(k) / 20.0;
                if t < 1.0 {
                    ends[0].lerp(ends[1], t)
                } else {
                    ends[1].lerp(ends[2], t - 1.0)
                }
            })
        })
        .collect();
    let look = (work - eyes).normalize();
    let across = DVec3::NEG_X.reject_from(look).normalize();
    let mut seen = (0, 0);
    for i in -12..=12 {
        for k in -12..=12 {
            let off = DVec3::new(f64::from(i), f64::from(k), 0.0) / 12.0;
            if off.length() > 1.0 {
                continue;
            }
            let (sin, cos) = sin_cos(wide * off.length());
            let round = (across * off.x + across.cross(look) * off.y).normalize_or_zero();
            let ray = look * cos + round * sin;
            let behind = sleeves.iter().any(|p| {
                let ahead = (*p - eyes).dot(ray);
                ahead > 0.0 && (*p - eyes - ray * ahead).length() < SLEEVE
            });
            seen.0 += i32::from(behind);
            seen.1 += 1;
        }
    }
    f64::from(seen.0) / f64::from(seen.1)
}

/// The ways the handle may point: from right and away to near and left (`work_push.rs` takes it
/// the other way round past that).
fn ways() -> impl Iterator<Item = f64> {
    (-6..=19).map(|k| f64::from(k) * 0.125)
}

#[test]
fn the_sleeves_leave_the_cut_in_sight() {
    let seen = (WORK, WORK + EYES);
    let mut stood = 0.0f64;
    for round in ways() {
        let (now, was) = (at_work(work(round, true)), at_work(work(round, false)));
        let [near, all] = [0.25, 0.7].map(|w| (hidden(&now, seen, w), hidden(&was, seen, w)));
        println!("handle {round:.2}: hidden near {near:.2?}, in all {all:.2?}");
        assert!(near.0 < 0.05, "handle {round}: {:.2} of the cut", near.0);
        assert!(all.0 < 0.17, "handle {round}: {:.2} of the view", all.0);
        stood = stood.max(near.1);
    }
    // (From a body left standing it is not so.)
    assert!(stood > 0.15, "{stood:.2}");
}

/// With nothing by the blade for the left hand to lie on, that arm hangs from the shoulders that
/// lean in, out of sight. (Left where the body stood, the eyes came down into its sleeve.)
#[test]
fn an_arm_with_nowhere_to_lie_stays_out_of_sight() {
    // (Where it was seen: the board's end to the left, the eyes over the left arm.)
    let aside = DVec3::new(0.22, WORK.y + EYES.y, -0.06) - (WORK + EYES);
    for round in ways() {
        let mut work = work(round, true);
        work.grip.position += aside;
        work.leans = work.leans.map(|(eyes, share)| (eyes + aside, share));
        work.rests = None;
        let mut bones = at_work(work);
        for bone in &mut bones {
            bone.position -= aside;
        }
        let [near, all] = [0.25, 0.7].map(|w| hidden(&bones, (WORK, WORK + EYES), w));
        println!("handle {round:.2}: hidden near {near:.2}, in all {all:.2}");
        assert!(near < 0.05, "handle {round}: {near:.2} of the cut");
        assert!(all < 0.17, "handle {round}: {all:.2} of the view");
    }
}

/// However the knife lies the wrist is bent as little as the arm can have it, a shoulder drawn
/// back for a handle that points to the right or nearer (square to the work: 65 degrees at the
/// most, 23 on the whole).
#[test]
fn the_wrist_is_not_wrung_to_the_knife() {
    let bends: Vec<f64> = ways()
        .map(|round| {
            let bones = at_work(work(round, true));
            let all = readings(&bones);
            let wrist = |r: &&super::anatomy::Reading| r.side == Some(0) && r.joint == "wrist bent";
            let bent = all.iter().find(wrist).expect("a wrist").angle;
            bent.abs().to_degrees()
        })
        .collect();
    let most = bends.iter().copied().fold(0.0, f64::max);
    let mean = bends.iter().sum::<f64>() / f64::from(u32::try_from(bends.len()).expect("few"));
    println!("bent {most:.0} deg at the most, {mean:.0} on the whole: {bends:.0?}");
    assert!(most < 57.0, "bent {most:.0} deg");
    assert!(mean < 20.0, "bent {mean:.0} deg on the whole");
}

#[test]
fn leaning_in_no_joint_of_an_arm_goes_past_a_persons() {
    let mut faults = Vec::new();
    for round in ways() {
        for r in readings(&at_work(work(round, true))) {
            // (Off the trunk leant with them, which is not drawn: not the shoulder.)
            let arm = ["elbow", "forearm turned", "wrist bent", "wrist sideways"];
            let past = r.past().to_degrees();
            if arm.contains(&r.joint) && past > 1.0 {
                faults.push(format!("handle {round}: {} {past:.0} past", r.joint));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// A saw pushed out farther than the arm goes: the trunk leans after it from the hips, the hand
/// stays closed on the handle, and near by nothing leans (ADR-0138).
#[test]
fn the_trunk_leans_after_what_the_arm_does_not_reach() {
    let mut most = 0.0f64;
    for k in 0..=8 {
        // Its handle upright, its blade ahead, from by the hip to where the lean ends.
        let at = DVec3::new(-0.2, 1.0, 0.25 + 0.05 * f64::from(k));
        let turn = DQuat::from_mat3(&DMat3::from_cols(DVec3::Y, DVec3::Z, DVec3::X));
        let work = gripped(at, turn, 0.0175);
        let bones = at_work(work);
        let rest = engineer().shapes()[0].rest(Hold::Grip(work.radius));
        let off = ((bones[5] * rest).position - at).length();
        let lean = (bones[1].rotation * DVec3::Y).angle_between(DVec3::Y);
        println!(
            "{:.2} m ahead: {:.1} mm off, {:.0} deg",
            at.z,
            off * 1e3,
            lean.to_degrees()
        );
        assert!(off < 5e-3, "{} m ahead the hand is {off} m off", at.z);
        assert!(k > 2 || lean < 0.02, "leans {lean} for what is near");
        most = most.max(lean);
    }
    assert!((0.1..0.7).contains(&most), "{most}");
}

/// Drawing a line with a point held as a pencil is, its tip `at` on a level face, the eyes on
/// [`WORK`] or come after it as far as the game's do (ADR-0134).
fn drawing(at: DVec3) -> (Work, DVec3) {
    let watched = at - (at - WORK).clamp_length_max(STILL);
    let (into, facing, right) = (DVec3::NEG_Y, DVec3::Z, DVec3::NEG_X);
    let turn = point_turn(DVec3::X, into, facing);
    let eyes = watched - into * EYES_POINT.x - facing * EYES_POINT.y - right * EYES_POINT.z;
    // (From the tip back to the grip, and on to the fingers: the shipped scribe's.)
    let work = Work {
        round: round_in_hand(turn, into, right),
        pinched: Some(0.024),
        leans: Some((eyes, 1.0)),
        rests: Some((
            watched - right * 0.15 - facing * 0.02,
            DVec3::Y,
            (facing * 0.8 + right * 0.6).normalize(),
        )),
        ..gripped(at - turn * (DVec3::X * 0.109), turn, 0.0126)
    };
    (work, eyes)
}

/// Where its tip may be: up to 6 cm from [`WORK`] each way.
fn tips() -> impl Iterator<Item = DVec3> {
    (-2..=2).flat_map(|i| {
        (-2..=2).map(move |k| WORK + DVec3::new(f64::from(i), 0.0, f64::from(k)) * 0.03)
    })
}

#[test]
fn over_a_line_being_drawn_the_arms_leave_it_in_sight() {
    for at in tips() {
        let (work, eyes) = drawing(at);
        let bones = at_work(work);
        let [near, all] = [0.25, 0.7].map(|w| hidden(&bones, (at, eyes), w));
        let off = at - WORK;
        println!("tip {off:.2}: hidden near {near:.2}, in all {all:.2}");
        assert!(near < 0.05, "tip {off}: {near:.2} of the line");
        assert!(all < 0.17, "tip {off}: {all:.2} of the view");
    }
}

#[test]
fn drawing_a_line_no_joint_of_an_arm_goes_past_a_persons() {
    let mut faults = Vec::new();
    for at in tips() {
        let bones = at_work(drawing(at).0);
        for r in readings(&bones) {
            let arm = ["elbow", "forearm turned", "wrist bent", "wrist sideways"];
            let past = r.past().to_degrees();
            if arm.contains(&r.joint) && past > 1.0 {
                faults.push(format!("tip {}: {} {past:.0} past", at - WORK, r.joint));
            }
        }
        // The hand stays over the wood: its back above it, not turned over under the handle.
        let wrist = bones[5].transform_point(bones::joints()[ELBOW[0] + 1].2);
        let up = (wrist - WORK).y;
        if !(0.0..0.12).contains(&up) {
            faults.push(format!("tip {}: the wrist {up:.3} m over", at - WORK));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// An open hand laid on something as the game does lies there with its palm, wherever over the
/// work it is, its wrist bent no further than one bends.
#[test]
fn an_empty_hand_lies_flat_on_what_it_rubs() {
    for at in tips() {
        let watched = at - (at - WORK).clamp_length_max(STILL);
        let (facing, right) = (DVec3::Z, DVec3::NEG_X);
        let eyes = watched + DVec3::Y * EYES_PALM.x - facing * EYES_PALM.y - right * EYES_PALM.z;
        let work = Work {
            leans: Some((eyes, 1.0)),
            ..rubbing(at, DVec3::Y, (at - (eyes + right * 0.25), facing))
        };
        let bones = at_work(work);
        let shape = engineer().shapes()[0];
        let palm = bones[5] * shape.rest(Hold::Open);
        let faces = bones[5].rotation * shape.palm;
        let off = (palm.position - work.grip.position).length();
        println!(
            "{:.2}: {:.1} mm off, faces {faces:.2}",
            at - WORK,
            off * 1e3
        );
        assert!(off < 0.01, "{off} m off");
        assert!(faces.dot(DVec3::NEG_Y) > 0.99, "the palm faces {faces}");
    }
}

#[path = "filing_tests.rs"]
mod filing;

#[path = "boring_tests.rs"]
mod boring;
