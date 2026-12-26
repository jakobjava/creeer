//! How the trunk goes along with the hands' work (ADR-0129): over it with the eyes, a shoulder
//! back for the hand that draws a blade nearer, and bent from the hips after what an arm alone
//! does not reach.

use super::arms::Reached;
use super::skeleton::{SHOULDER, then};
use super::working::Work;
use creeer_math::Frame64;
use creeer_math::det::atan2;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::character::bones;

/// Leaning in, the shoulders come along with the eyes: how far under them and behind them the
/// middle of the shoulders is (m), and how far the trunk is bent over (rad). (Lower the wrists
/// bend to their limit and the elbows are in the bench; higher the sleeves are before the eyes.)
const UNDER: f64 = 0.12;
const BEHIND: f64 = 0.19;
const BENT_OVER: f64 = 0.7;
/// How far the trunk turns its right shoulder back (rad) for a handle that points to the right or
/// nearer, and from how far away of the right to how far near of it (rad). (Square to the work,
/// the wrist was bent 40-70° there: the user, 2026-12-24.)
const SHOULDER_BACK: f64 = 0.6;
const POINTS: (f64, f64) = (-0.35, 0.1);

/// The most the trunk bends from the hips after what the arm alone does not reach (rad: 34
/// degrees to a side, 60 forward, as over a table), and the places tried.
const BENDS: f64 = 0.6;
const BOWS: f64 = 1.05;
const BENT_IN: u32 = 12;
/// How much nearer (m) it has to come for that, if it does not reach.
const NEARER: f64 = 0.02;
/// So near the hips on the level (m) it is at the player's side, not before them.
const BESIDE: f64 = 0.4;
/// Unless it is so far under them (m), lower than a hand hangs: then only so near (m). (A saw on the
/// ground was in the hand at 0.41 m and 26 cm out of it at 0.37 m.)
const UNDER_HIPS: (f64, f64) = (0.36, 0.15);

/// How far the trunk is turned for the hand on `work`'s handle (rad about up).
pub(super) fn shoulder_back(work: &Work, (up, forward): (DVec3, DVec3)) -> f64 {
    if work.pinched.is_some() || work.flat.is_some() {
        return 0.0;
    }
    let handle = work.grip.rotation * DVec3::NEG_Y;
    let near = atan2(-handle.dot(forward), handle.dot(forward.cross(up)));
    let share = ((near - POINTS.0) / (POINTS.1 - POINTS.0)).clamp(0.0, 1.0);
    // (Pointing left or away past half round, it is as good as square again.)
    let half = std::f64::consts::PI;
    let share = share * ((half - near) / 0.8).clamp(0.0, 1.0);
    -SHOULDER_BACK * share * share * (3.0 - 2.0 * share)
}

/// A trunk turned `by` (rad) about `up` on its `hips`.
pub(super) fn twisted(by: f64, (hips, up): (DVec3, DVec3)) -> Frame64 {
    let turn = DQuat::from_axis_angle(up, by);
    Frame64::new(hips - turn * hips, turn)
}

/// `torso` as it is with the eyes leant over to `eyes`, a `share` of the way there, and turned
/// `round`.
pub(super) fn leant(
    torso: Frame64,
    (eyes, share): (DVec3, f64),
    round: f64,
    (up, forward): (DVec3, DVec3),
) -> Frame64 {
    let joints = bones::joints();
    let middle = 0.5 * (joints[SHOULDER[0]].2 + joints[SHOULDER[1]].2);
    let over = DQuat::from_axis_angle(up.cross(forward).normalize_or(DVec3::X), BENT_OVER);
    let turn = (over * DQuat::from_axis_angle(up, round) * torso.rotation).normalize();
    let to = eyes - up * UNDER - forward * BEHIND - turn * middle;
    Frame64::new(
        torso.position.lerp(to, share),
        torso.rotation.slerp(turn, share).normalize(),
    )
}

/// How far from the hips the trunk of `bones` bends over towards what its right hand holds (`at`,
/// the elbow `swivel` out) for the arm to reach it: the turn about the hips, none if it does.
pub(super) fn bent_after(at: &Reached, hips: DVec3, swivel: f64) -> Frame64 {
    let way = (at.held.position - hips).reject_from(at.up);
    let axis = at.up.cross(way).normalize_or(DVec3::X);
    let bent = |angle: f64| {
        let turn = DQuat::from_axis_angle(axis, angle);
        Frame64::new(hips - turn * hips, turn)
    };
    let reaches = |angle: f64| {
        let torso = then(&bent(angle), at.torso);
        let leaning = Reached {
            torso: &torso,
            ..*at
        };
        leaning.reaches(swivel)
    };
    let low = (hips - at.held.position).dot(at.up) > UNDER_HIPS.0;
    let beside = if low { UNDER_HIPS.1 } else { BESIDE };
    if way.length() < beside || reaches(0.0) {
        return Frame64::IDENTITY;
    }
    let ahead = way.normalize_or_zero().dot(at.forward).max(0.0);
    let most = BENDS + (BOWS - BENDS) * ahead;
    if !reaches(most) {
        // As near as it comes; and not at all for a little (it comes no nearer).
        let short = |angle: f64| {
            let torso = then(&bent(angle), at.torso);
            let leaning = Reached {
                torso: &torso,
                ..*at
            };
            leaning.forearm(swivel).1
        };
        let nearest = (1..=4)
            .map(|k| most * 0.25 * f64::from(k))
            .map(|angle| (short(angle), angle))
            .fold(
                (short(0.0) - NEARER, 0.0),
                |a, b| if b.0 < a.0 { b } else { a },
            );
        return bent(nearest.1);
    }
    let (mut lo, mut hi) = (0.0, most);
    for _ in 0..BENT_IN {
        let mid = 0.5 * (lo + hi);
        if reaches(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    bent(hi)
}
