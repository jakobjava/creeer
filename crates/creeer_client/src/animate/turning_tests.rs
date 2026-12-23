//! Turning and facing measured (2026-12-10, ADR-0023 amended): the pelvis, trunk, head and
//! feet through a flick, a slow turn, jitter, a reversal, a strafe past a fixed gaze and a
//! walking turn of the view. The bounds are the design's own: the pelvis's yaw caps
//! (`facing.rs`, per frame at 60 fps), the ragdoll's twist limits, a planted sole's corner
//! not moving while it touches (4 mm a frame allows for the leg's reach as the hips pass over
//! it), and a planted foot not turning at all.

use super::feet::{self, Ground};
use super::*;
use creeer_math::det;
use creeer_sim::character::bones;

/// A plane through the origin of normal `normal` (as in `animate_tests`).
struct Plane {
    normal: DVec3,
}

impl Ground for Plane {
    fn under(&self, at: DVec3, up: DVec3) -> Option<(DVec3, DVec3)> {
        let t = at.dot(self.normal) / up.dot(self.normal);
        (t.abs() < 2.0).then(|| (at - up * t, self.normal))
    }
    fn depth(&self, at: DVec3) -> f64 {
        -100.0 - at.y
    }
}

/// The sole's corners at rest under each foot (m).
fn soles(side: usize) -> [DVec3; 4] {
    let c = bones::centres()[skeleton::FOOT[side]];
    let (x, z) = (0.05, [feet::HEEL_EDGE, feet::TOE_EDGE]);
    [
        DVec3::new(c.x - x, 0.0, z[0]),
        DVec3::new(c.x + x, 0.0, z[0]),
        DVec3::new(c.x - x, 0.0, z[1]),
        DVec3::new(c.x + x, 0.0, z[1]),
    ]
}

/// Signed yaw about the flat ground's up (rad).
fn yaw(b: &Frame64) -> f64 {
    let f = (b.rotation * DVec3::Z)
        .reject_from(DVec3::Y)
        .normalize_or_zero();
    det::atan2(f.x, f.z)
}

fn wrapped(a: f64) -> f64 {
    (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

/// What a turning measured.
#[derive(Debug, Default)]
struct Turned {
    /// Last frame's pelvis, trunk and head yaw errors against the way attended (rad).
    pelvis_err: f64,
    head_err: f64,
    /// The most the trunk turned from the pelvis, and the head from the pelvis (rad).
    back_max: f64,
    head_max: f64,
    /// The most the pelvis turned in one frame, and a planted foot turned in one frame (rad).
    pelvis_step: f64,
    foot_step: f64,
    /// The most a corner touching the ground moved in a frame (m).
    slide: f64,
    /// Feet set down after `event` (s).
    steps: usize,
    /// First time after `event` the head faced the way attended within 0.25 rad (s from the
    /// start); the pelvis yaw range over the whole run (rad).
    head_settled: Option<f64>,
    pelvis_range: f64,
}

/// Plays `frames` at 60 fps: the body at `centre(t)`, looking `look(t)` if seen through its
/// eyes, attending otherwise to its travel. `event` is when the turn being measured begins.
fn turned<C: FnMut(f64) -> DVec3, L: FnMut(f64) -> Option<DVec3>>(
    frames: usize,
    event: f64,
    mut centre: C,
    mut look: L,
) -> Turned {
    let flat = Plane { normal: DVec3::Y };
    let dt = 1.0 / 60.0;
    let wrap = wrapped;
    let mut animator = Animator::default();
    let mut out = Turned::default();
    let (mut prev, mut prev_corners, mut was_down) = (
        Vec::<f64>::new(),
        [Vec::<DVec3>::new(), Vec::<DVec3>::new()],
        [true; 2],
    );
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..frames {
        #[allow(clippy::cast_precision_loss)]
        let t = k as f64 * dt;
        let lk = look(t);
        animator.looking(9, lk);
        let body = Body::Standing(centre(t), DQuat::IDENTITY);
        let bones = animator.bones(9, &body, dt, &flat);
        let st = &animator.states[&9];
        let yaws: Vec<f64> = bones.iter().map(yaw).collect();
        let attend = lk.map(|w| det::atan2(w.x, w.z)).unwrap_or(yaws[0]);
        out.pelvis_err = wrap(attend - yaws[0]);
        out.head_err = wrap(attend - yaws[2]);
        out.back_max = out.back_max.max(wrap(yaws[1] - yaws[0]).abs());
        out.head_max = out.head_max.max(wrap(yaws[2] - yaws[0]).abs());
        (lo, hi) = (lo.min(yaws[0]), hi.max(yaws[0]));
        out.pelvis_range = hi - lo;
        if t >= event && out.head_settled.is_none() && out.head_err.abs() < 0.25 {
            out.head_settled = Some(t);
        }
        if !prev.is_empty() {
            out.pelvis_step = out.pelvis_step.max(wrap(yaws[0] - prev[0]).abs());
        }
        prev = yaws.clone();
        if let Some(feet) = st.feet {
            for side in 0..2 {
                if feet[side].down && !was_down[side] && t >= event {
                    out.steps += 1;
                }
                was_down[side] = feet[side].down;
                let corners: Vec<DVec3> = soles(side)
                    .iter()
                    .map(|p| bones[skeleton::FOOT[side]].transform_point(*p))
                    .collect();
                if feet[side].down && !prev_corners[side].is_empty() {
                    out.foot_step = out.foot_step.max(
                        wrap(
                            yaw(&bones[skeleton::FOOT[side]])
                                - prev_foot_yaw(&prev_corners[side], side),
                        )
                        .abs(),
                    );
                    for (a, b) in corners.iter().zip(&prev_corners[side]) {
                        if a.y.abs() < 0.0015 && b.y.abs() < 0.0015 {
                            out.slide = out.slide.max((*a - *b).length());
                        }
                    }
                }
                prev_corners[side] = if feet[side].down { corners } else { Vec::new() };
            }
        }
    }
    out
}

/// The foot's yaw as its corners lay last frame (the yaw of the line through them).
fn prev_foot_yaw(corners: &[DVec3], _side: usize) -> f64 {
    let f = corners[2] - corners[0];
    det::atan2(f.x, f.z)
}

/// A way on the horizon at `deg` (atan2 convention: 0 is +Z, 90 is +X).
fn dir(deg: f64) -> DVec3 {
    let (s, c) = det::sin_cos(deg.to_radians());
    DVec3::new(s, 0.0, c)
}

/// Position from setting off at 4 m/s² (the walk force on this mass) to a cruise.
fn ramp(t: f64, v: f64) -> f64 {
    if t < v / 4.0 {
        2.0 * t * t
    } else {
        v * v / 8.0 + v * (t - v / 4.0)
    }
}

#[test]
fn a_standing_about_face_turns_the_body_behind_the_head_without_sliding() {
    let height = creeer_sim::character::heights().0;
    let c0 = DVec3::new(0.0, height, 0.0);
    // A 180° flick of the view at t=1, held. Before: the body never turned at all (the lerp
    // stuck on exactly opposite vectors); turning near it, it whipped, and the planted soles
    // spun with the heading.
    let out = turned(
        420,
        1.0,
        |_| c0,
        |t| Some(dir(if t < 1.0 { 0.0 } else { 180.0 })),
    );
    println!("flick 180: {out:?}");
    // The head is round within a comfortable time, the pelvis within its comfort of the way
    // (43°, half the twists, left to the head and trunk: standing, a person half-turned).
    let settled = out.head_settled.expect("the head comes round");
    assert!(settled < 3.0, "head settled at {settled} s: {out:?}");
    assert!(out.head_err.abs() < 0.25, "{out:?}");
    assert!(out.pelvis_err.abs() < 0.9, "{out:?}");
    // No snap: the pelvis at its standing cap (2.8 rad/s since ADR-0128: half round in the
    // 1.5 to 2 s people take; 1.2 rad/s left what they carried behind them), a frame's worth.
    assert!(out.pelvis_step < 2.8 / 60.0 + 1e-6, "{out:?}");
    // Within the ragdoll's twists, trunk and head together (0.5 + 1.0 rad).
    assert!(out.back_max < 0.56 && out.head_max < 1.56, "{out:?}");
    // Planted soles neither slide nor turn; the feet step round to follow (at least 3 steps).
    assert!(out.slide < 0.004, "{out:?}");
    assert!(out.foot_step < 0.02, "{out:?}");
    assert!(out.steps >= 3, "{out:?}");
}

#[test]
fn a_slow_standing_turn_steps_the_feet_round_instead_of_twisting_them() {
    let height = creeer_sim::character::heights().0;
    let c0 = DVec3::new(0.0, height, 0.0);
    let out = turned(
        420,
        1.0,
        |_| c0,
        |t| {
            Some(dir(if t < 1.0 {
                0.0
            } else {
                (90.0 * (t - 1.0) / 3.0).min(90.0)
            }))
        },
    );
    println!("slow 90: {out:?}");
    assert!(out.head_err.abs() < 0.25, "{out:?}");
    assert!(out.pelvis_err.abs() < 0.9, "{out:?}");
    assert!(out.slide < 0.004, "{out:?}");
    assert!(out.foot_step < 0.02, "{out:?}");
    assert!(out.steps >= 1, "{out:?}");
}

#[test]
fn a_strafe_past_a_fixed_view_keeps_facing_the_view() {
    let height = creeer_sim::character::heights().0;
    // Travelling sideways (+X) while looking +Z: the pelvis stays square to the view (the
    // gait steps sideways), instead of flipping sideways to the way travelled.
    let out = turned(
        360,
        0.5,
        |t| DVec3::new(ramp(t, 1.4), height, 0.0),
        |_| Some(DVec3::Z),
    );
    println!("strafe by fixed view: {out:?}");
    assert!(out.pelvis_range < 0.35, "{out:?}");
    assert!(out.pelvis_err.abs() < 0.35, "{out:?}");
    assert!(out.slide < 0.004, "{out:?}");
    assert!(out.foot_step < 0.02, "{out:?}");
}

#[test]
fn jitter_in_the_view_moves_the_head_not_the_body() {
    let height = creeer_sim::character::heights().0;
    let c0 = DVec3::new(0.0, height, 0.0);
    let out = turned(
        300,
        0.0,
        |_| c0,
        |t| Some(dir(3.0 * det::sin(std::f64::consts::TAU * 3.0 * t))),
    );
    println!("jitter: {out:?}");
    // ±3° of mouse jitter: the pelvis does not follow it round (0.35 rad of range is the
    // assert's slack over the measured hundredths), the planted feet do not twist with it.
    assert!(out.pelvis_range < 0.35, "{out:?}");
    assert!(out.foot_step < 0.02, "{out:?}");
    assert!(out.slide < 0.004, "{out:?}");
}

#[test]
fn walking_backwards_turns_round_smoothly_behind_the_steps() {
    let height = creeer_sim::character::heights().0;
    // Seen from elsewhere (no view told): walk +Z, stop, walk back −Z. The body comes round
    // to the new way in step pulses, never snapping, the soles not sliding.
    let out = turned(
        720,
        3.0,
        |t| {
            let z = if t < 3.0 {
                ramp(t, 1.4)
            } else if t < 3.35 {
                ramp(3.0, 1.4) + 1.4 * (t - 3.0) - 2.0 * (t - 3.0) * (t - 3.0)
            } else if t < 3.7 {
                ramp(3.0, 1.4) + 0.245
            } else {
                ramp(3.0, 1.4) + 0.245 - ramp(t - 3.7, 1.4)
            };
            DVec3::new(0.0, height, z)
        },
        |_| None,
    );
    println!("reversal: {out:?}");
    assert!(out.pelvis_step < 0.06, "{out:?}"); // walking cap 3 rad/s at 60 fps, with slack
    assert!(out.slide < 0.004, "{out:?}");
    assert!(out.foot_step < 0.02, "{out:?}");
}

#[test]
fn turning_the_view_walking_turns_the_body_behind_it_without_slide() {
    let height = creeer_sim::character::heights().0;
    let out = turned(
        480,
        1.5,
        |t| DVec3::new(0.0, height, ramp(t, 1.4)),
        |t| {
            Some(dir(if t < 1.5 {
                0.0
            } else if t < 2.5 {
                90.0 * (t - 1.5)
            } else {
                90.0
            }))
        },
    );
    println!("walking view turn: {out:?}");
    assert!(out.head_err.abs() < 0.25, "{out:?}");
    assert!(out.pelvis_step < 0.06, "{out:?}");
    assert!(out.slide < 0.004, "{out:?}");
    assert!(out.foot_step < 0.02, "{out:?}");
}
