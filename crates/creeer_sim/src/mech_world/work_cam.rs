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
/// give the tick's anticipated shaft travel `speed·dt`.
///
/// Sampling is interval-exact (round-1 item 5): the torque is the contact
/// lift change over the tick's whole anticipated interval divided by its
/// angle, segmented at the flank boundaries. Tick-start sampling leaked
/// on adversarial walks (a forward jump sampled where dlift/dθ≈0 charged
/// nothing for the potential gained). Over any prescribed angle path the
/// contact segments telescope exactly: Στ·Δθ = −m·g·h·(contact Δlift).
#[allow(clippy::float_cmp)] // segment ends are either `end` itself or a boundary constant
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
    let (lift, dlift_dtheta) = cam_phase(wrapped);
    let forward = speed > 0.0;
    let dtheta = speed * dt;
    if dtheta == 0.0 {
        // At rest the flank holds the hammer statically (conservative load
        // at this angle); the peak can only be where the hammer is.
        return (
            lift,
            peak.max(lift),
            -hammer_mass * g * lift_m * dlift_dtheta,
            None,
        );
    }
    // Walk the anticipated interval [wrapped, wrapped+dtheta], splitting at
    // the flank boundaries (multiples of TAU and of the drop point): contact
    // lift changes telescope per segment; the forward fall segment is free.
    let drop_tau = CAM_DROP_AT * TAU;
    let end = wrapped + dtheta;
    let dist_to = |from: f64, target: f64| -> f64 {
        // Distance from `from` to the next angle ≡ target (mod TAU) in the
        // direction of travel; a full turn if already there.
        let d = if forward {
            (target - from).rem_euclid(TAU)
        } else {
            (from - target).rem_euclid(TAU)
        };
        if d == 0.0 { TAU } else { d }
    };
    let (mut dl_contact, mut peak_cand, mut crossed_wrap) = (0.0f64, peak, false);
    // Peak over the pre-wrap part of the tick only: a strike pays that, and
    // the post-wrap end lift becomes the new peak instead (round-3 item 1 —
    // including post-wrap lift in the strike paid it twice).
    let (mut peak_pre_wrap, mut past_wrap) = (peak, false);
    let mut cur = wrapped;
    loop {
        let d_wrap = dist_to(cur, 0.0);
        let d_drop = dist_to(cur, drop_tau);
        let (dist, at_wrap) = if d_wrap <= d_drop {
            (d_wrap, true)
        } else {
            (d_drop, false)
        };
        let seg_end = if forward {
            let e = cur + dist;
            if e >= end { end } else { e }
        } else {
            let e = cur - dist;
            if e <= end { end } else { e }
        };
        let crosses_here = seg_end != end && at_wrap && forward;
        if crosses_here {
            crossed_wrap = true;
        }
        let (l_cur, _) = cam_phase(cur);
        let (l_end, _) = cam_phase(seg_end);
        peak_cand = peak_cand.max(l_cur).max(l_end);
        if !past_wrap {
            peak_pre_wrap = peak_pre_wrap.max(l_cur).max(l_end);
        }
        let mid_phase = (cur + (seg_end - cur) * 0.5).rem_euclid(TAU) / TAU;
        let free_fall = forward && mid_phase >= CAM_DROP_AT;
        if !free_fall {
            dl_contact += l_end - l_cur;
        }
        if seg_end == end {
            break;
        }
        if crosses_here {
            past_wrap = true;
        }
        cur = seg_end;
    }
    // Backward traversal is always contact (free-fall is forward-only), and
    // the lift profile is continuous at both boundaries, so on any backward
    // tick the net potential the shaft has paid for is the end-of-tick lift:
    // the peak follows the lift down to it — wrap-crossing ticks included
    // (round-2 item 1: keeping the traversed peak there struck stale
    // potential on the next forward tick). Forward ticks keep the
    // interval-maximum candidate.
    let mut peak = if !forward {
        cam_phase(end).0
    } else {
        peak_cand
    };
    let load_torque = -hammer_mass * g * lift_m * dl_contact / dtheta;
    // Forward crossing of the fall's end (the wrap at angle 0): the hammer,
    // falling free since the flank left it, meets the anvil. The strike
    // pays the pre-wrap peak only; lift gained past the wrap this tick was
    // paid for by contact work this tick and becomes the new peak, not
    // strike energy (round-3 item 1). Landing exactly at the wrap leaves
    // peak 0, as before.
    let strike = if forward && (crossed_wrap || end >= TAU) && peak_pre_wrap > 1e-9 {
        let h = peak_pre_wrap * lift_m;
        let energy = hammer_mass * g * h;
        let v_hit = (2.0 * g * h).max(0.0).sqrt();
        peak = cam_phase(end).0;
        Some((energy, hammer_mass * v_hit))
    } else {
        None
    };
    (lift, peak, load_torque, strike)
}
