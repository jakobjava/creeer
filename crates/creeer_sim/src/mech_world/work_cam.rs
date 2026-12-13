//! Trip-hammer cam lobe: profile and follower law (audit M1; ADR-0045 primitives).
//! Split from `work.rs` for the 400-line gate.

use creeer_math::det;
use std::f64::consts::{PI, TAU};

/// Cam lobe profile from shaft angle `angle` (rad, `[0, 2π)`): returns `(lift_01, dlift_dtheta)`.
/// Lifts smoothly over `[0, 0.82 * TAU)` and falls smoothly over `[0.82 * TAU, TAU)` —
/// continuous everywhere (audit M1): the old instant drop charged ~no work when the
/// shaft was rocked backwards across it, minting `m·g·h` per cycle. A real trip cam's
/// drop face is steep but not discontinuous; this flank is that face at simulation
/// resolution (the rendered lobe contour mirrors it; see the ADR).
pub const CAM_DROP_AT: f64 = 0.82;

pub fn cam_phase(angle: f64) -> (f64, f64) {
    let phase = angle.rem_euclid(TAU) / TAU;
    if phase < CAM_DROP_AT {
        let u = phase / CAM_DROP_AT;
        // Smooth cosine rise from 0 to 1.
        let (s, c) = det::sin_cos(PI * u);
        let lift = 0.5 * (1.0 - c);
        let dlift_dtheta = (0.5 * PI * s) / (CAM_DROP_AT * TAU);
        (lift, dlift_dtheta)
    } else {
        // Smooth cosine fall from 1 back to 0 over the remaining arc.
        let u = (phase - CAM_DROP_AT) / (1.0 - CAM_DROP_AT);
        let (s, c) = det::sin_cos(PI * u);
        let lift = 0.5 * (1.0 + c);
        let dlift_dtheta = -(0.5 * PI * s) / ((1.0 - CAM_DROP_AT) * TAU);
        (lift, dlift_dtheta)
    }
}

/// Gravity load torque (N·m) on a trip-hammer cam shaft while lifting `hammer_mass` (kg)
/// by `lift` (m) under gravity `g` (m/s²), the hammer's peak lift since its last drop,
/// and a strike if the hammer fell this tick:
/// returns `(lift, peak, load_torque, strike)` with `strike = (energy_j, impulse_n_s)`.
///
/// The follower contact is unilateral (audit M1). While the cam lifts the hammer —
/// the rise in either direction, and the fall traversed backwards — the load is the
/// conservative `-m·g·h·dlift/dθ`. Traversing the fall forward the hammer drops away
/// from the flank (its weight leaves the shaft entirely: no returned work, or the
/// strike would be paid twice) and lands at the fall's end, striking with the energy
/// of the height it was lifted to (`peak`), which the shaft demonstrably paid.
/// `angle` is the wrapped shaft angle at this tick's start `[0, 2π)`; `speed`/`dt`
/// reconstruct where it stood last tick to detect the forward fall-end crossing.
pub fn cam_step(
    peak: f64,
    angle: f64,
    speed: f64,
    dt: f64,
    lift_m: f64,
    hammer_mass: f64,
    g: f64,
) -> (f64, f64, f64, Option<(f64, f64)>) {
    let wrapped = angle.rem_euclid(TAU);
    let phase = wrapped / TAU;
    let (lift, dlift_dtheta) = cam_phase(wrapped);
    let on_fall = phase >= CAM_DROP_AT;
    let forward = speed > 0.0;
    // Peak hammer height since the last drop. Lowering the hammer backwards
    // down the rise returns its potential to the shaft, so the peak follows
    // it down; every other traverse can only raise the height (or hold it
    // while the hammer falls free along the flank).
    let mut peak = if speed < 0.0 && !on_fall {
        lift
    } else {
        peak.max(lift)
    };
    let load_torque = if on_fall && forward {
        0.0
    } else {
        -hammer_mass * g * lift_m * dlift_dtheta
    };
    // Forward crossing of the fall's end (the wrap at angle 0): the hammer,
    // falling free since the flank left it, meets the anvil.
    let crossed_fall_end = forward && wrapped - speed * dt < 0.0;
    let strike = if crossed_fall_end && peak > 1e-9 {
        let h = peak * lift_m;
        let energy = hammer_mass * g * h;
        let v_hit = (2.0 * g * h).max(0.0).sqrt();
        peak = 0.0;
        Some((energy, hammer_mass * v_hit))
    } else {
        None
    };
    (lift, peak, load_torque, strike)
}
