//! How the left hand comes to the wood and goes back, as the player sees it leaning in.

use super::super::anatomy::readings;
use super::super::arms::tests::{DT, Flat, KEY, centre, engineer};
use super::super::skeleton::ELBOW;
use super::super::{Animator, Body, Work};
use super::{HAND, LEFT};
use crate::work_view::gripped;
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::character::{bones, heights};

/// Where the work is before the body (which faces +z, its right at -x), and the eyes from it.
const WORK: DVec3 = DVec3::new(-0.14, 0.92, 0.45);
const EYES: DVec3 = DVec3::new(0.08, 0.32, -0.20);
/// How long the eyes take to lean in (s; `work_view.rs`).
const LEANS: f64 = 0.35;

fn work(leant: f64) -> Work {
    let hand = DMat3::from_cols(DVec3::Z, DVec3::X, DVec3::Y);
    let tool = DMat3::from_cols(DVec3::X, DVec3::Z, DVec3::NEG_Y);
    Work {
        slant: true,
        leans: Some((WORK + EYES, leant)),
        rests: Some((
            WORK + DVec3::new(0.15, 0.0, -0.02),
            DVec3::Y,
            DVec3::new(-0.6, 0.0, 0.8),
        )),
        ..gripped(
            WORK - DVec3::X * 0.12,
            DQuat::from_mat3(&(tool * hand)),
            0.012,
        )
    }
}

/// The points along the left arm from the elbow to the fingers.
fn arm(bones: &[Frame64]) -> Vec<DVec3> {
    let joints = bones::joints();
    let rest = engineer().shapes()[LEFT].rest(super::Hold::Open);
    let elbow = bones[HAND - 1].transform_point(joints[ELBOW[LEFT]].2);
    let wrist = bones[HAND].transform_point(joints[ELBOW[LEFT] + 1].2);
    let palm = (bones[HAND] * rest).position;
    (0..=10)
        .map(|k| f64::from(k) / 10.0)
        .flat_map(|t| [elbow.lerp(wrist, t), wrist.lerp(palm, t)])
        .collect()
}

/// Leaning in the hand is seen to come: it takes its time, keeps off the face and the middle of
/// the view, comes down on the wood, and goes back the same way.
#[test]
fn the_left_hand_comes_to_the_wood_past_the_face_not_through_it() {
    let mut animator = Animator::default();
    animator.set_hands(engineer());
    let body = Body::Standing(centre(), DQuat::IDENTITY);
    let mut bones = animator.bones(KEY, &body, DT, &Flat);
    let stood = centre() + DVec3::Y * (1.68 - heights().0) + DVec3::Z * 0.1;
    let (mut near, mut before, mut fast, mut past) = (f64::MAX, f64::MAX, 0.0f64, 0.0f64);
    let mut was = *arm(&bones).last().expect("a palm");
    let mut there = None;
    // (2.4 s of it.)
    let steps = 144;
    for k in 0..steps {
        let t = f64::from(k) * DT;
        let on = t < 1.2;
        let leant = if on {
            t / LEANS
        } else {
            1.0 - (t - 1.2) / LEANS
        };
        let leant = leant.clamp(0.0, 1.0);
        let leant = leant * leant * (3.0 - 2.0 * leant);
        animator.works(KEY, on.then(|| work(leant)));
        bones = animator.bones(KEY, &body, DT, &Flat);
        let eyes = stood.lerp(WORK + EYES, leant);
        let look = (WORK - eyes).normalize();
        let points = arm(&bones);
        for p in &points {
            near = near.min((*p - eyes).length());
            before = before.min((*p - eyes).normalize().angle_between(look).to_degrees());
        }
        let palm = *points.last().expect("a palm");
        fast = fast.max((palm - was).length() / DT);
        was = palm;
        let off = (palm - work(1.0).rests.expect("a place").0).length();
        if on && off < 0.01 {
            there.get_or_insert(t);
        }
        for r in readings(&bones).iter().filter(|r| r.side == Some(LEFT)) {
            if r.past().to_degrees() > past {
                past = r.past().to_degrees();
            }
        }
    }
    println!(
        "nearest the eyes {near:.2} m, {before:.0} deg off the work, at most {fast:.1} m/s, there after {there:?} s, past its range {past:.0} deg"
    );
    let there = there.expect("it lies there");
    assert!((0.4..0.9).contains(&there), "there after {there:.2} s");
    assert!(near > 0.2, "{near:.2} m off the eyes");
    assert!(before > 15.0, "{before:.0} deg off the middle of the view");
    assert!(fast < 4.0, "{fast:.1} m/s");
    assert!(past < 3.0, "a joint {past:.0} deg past its range");
}

/// What is out of the arm's reach it does not hold itself out to: it hangs by the side.
#[test]
fn the_left_hand_is_not_held_out_to_what_it_cannot_reach() {
    let palm_at = |rests: Option<f64>| {
        let mut animator = Animator::default();
        animator.set_hands(engineer());
        let body = Body::Standing(centre(), DQuat::IDENTITY);
        let mut bones = animator.bones(KEY, &body, DT, &Flat);
        for _ in 0..120 {
            let mut at = work(1.0);
            let far = at.rests.take();
            at.rests = rests.and_then(|x| far.map(|(p, n, f)| (p + DVec3::X * x, n, f)));
            animator.works(KEY, Some(at));
            bones = animator.bones(KEY, &body, DT, &Flat);
        }
        *arm(&bones).last().expect("a palm")
    };
    let (hangs, near, far) = (palm_at(None), palm_at(Some(0.0)), palm_at(Some(1.0)));
    assert!(
        (near - hangs).length() > 0.1,
        "it does not come where it reaches"
    );
    assert!(
        (far - hangs).length() < 0.02,
        "held out to {far}, not {hangs}"
    );
}
