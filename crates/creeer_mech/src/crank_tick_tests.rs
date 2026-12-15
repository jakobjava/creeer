//! Carried review minors from the crank-slider merge, at the game's
//! production tick (h = 1/60 s): the 1 ms legs in `crank_tests` pin the
//! closed forms; these pin energy/latch behaviour and the in-motion
//! slider-speed identity at the tick the game actually steps.

use crate::crank_tests::{analytic_j, analytic_x, closes};
use crate::{Drivetrain, Element};
use creeer_math::glam::DVec3;

/// Carried review minor (crank-slider merge): the 1 ms legs above pin the
/// closed forms, but the game steps drivetrains at the production tick
/// h = 1/60 s. At that tick a smooth 100 rpm reciprocation must neither gain
/// energy nor trip the backward-Euler latch (`step::latch_fallback`): the
/// midpoint row does no work for any Jacobian, and the latch tolerance is
/// 16× the midpoint rule's own O(h²) endpoint error, so smooth motion stays
/// on the midpoint row and every joule the element books is rounding, not
/// latch heat. The rated machine of the research (§1.5): r = 0.22 m,
/// L = 1.2 m, 45 kg gate on an 11 kg·m² flywheel at ω₀ = 10.5 rad/s.
#[test]
fn production_tick_crank_slider_gains_no_energy_and_never_latches() {
    let (r, l) = (0.22, 1.2);
    let h = 1.0 / 60.0;
    let mut d = Drivetrain::new();
    let crank = d.part(11.0, DVec3::Z);
    let slider = d.slider(45.0, DVec3::X);
    let elem = d.add(Element::CrankSlider {
        a: crank,
        b: slider,
        crank_radius: r,
        pitman_len: l,
    });
    d.set_coord(crank, 0.0);
    d.set_coord(slider, analytic_x(0.0, r, l));
    d.set_speed(crank, 10.5);
    let ke0 = d.stored();
    let mut prev_sector = d.coord(crank) / std::f64::consts::PI;
    let mut crossings = 0.0;
    for i in 0..600 {
        let report = d.step(h, DVec3::ZERO);
        assert!(report.settled, "step {i}: {report:?}");
        let now = d.stored();
        assert!(
            now <= ke0 * (1.0 + 1e-9),
            "step {i}: gained energy at the production tick, {now} over {ke0}"
        );
        assert!(now.is_finite() && d.speed(slider).is_finite());
        let sector = d.coord(crank) / std::f64::consts::PI;
        if sector.floor() > prev_sector.floor() {
            crossings += sector.floor() - prev_sector.floor();
            prev_sector = sector;
        }
    }
    assert!(crossings >= 30.0, "crossings {crossings} over 10 s");
    // No latch: the element booked no heat beyond rounding (a latched step
    // books the stopping work as this element's loss — joules, not 1e-9).
    let heat = d.take_heat(elem);
    assert!(
        heat.abs() < 1e-6 * ke0,
        "element heat {heat} J over 10 s at h=1/60 (ke0 {ke0} J): the latch fired"
    );
    assert!(
        (d.stored() / ke0 - 1.0).abs() < 1e-6,
        "kinetic {} of {}",
        d.stored(),
        ke0
    );
    assert!(closes(&d) < 1e-10, "ledger {}", closes(&d));
}

/// Carried review minor (crank-slider merge): in motion the slider's speed
/// *is* dx/dθ·ω. The midpoint row enforces v_mid = J·ω_mid exactly at the
/// predictor's Jacobian angle θ_old + ½h·ω_old; measured at the true
/// trapezoid midpoint θ_mid = θ_old + ½h·ω_mid it differs by the
/// predictor's O(h²) angle offset times |J'| = |x″|, bounded by the same
/// (h·ω)²·r/(1 − (r/L)²) family the latch uses for its endpoint error
/// (`step::latch_fallback`). Asserted every production-tick step, not sampled.
#[test]
fn slider_speed_is_jacobian_times_crank_speed_in_motion() {
    let (r, l) = (0.22, 1.2);
    let h = 1.0 / 60.0;
    let mut d = Drivetrain::new();
    let crank = d.part(11.0, DVec3::Z);
    let slider = d.slider(45.0, DVec3::X);
    d.add(Element::CrankSlider {
        a: crank,
        b: slider,
        crank_radius: r,
        pitman_len: l,
    });
    d.set_coord(crank, 0.7);
    d.set_coord(slider, analytic_x(0.7, r, l));
    d.set_speed(crank, 10.5);
    d.set_speed(slider, analytic_j(0.7, r, l) * 10.5);
    let mut worst_mid = 0.0_f64;
    let mut worst_end = 0.0_f64;
    for i in 0..600 {
        let (t0, w0, v0) = (d.coord(crank), d.speed(crank), d.speed(slider));
        let report = d.step(h, DVec3::ZERO);
        assert!(report.settled, "step {i}: {report:?}");
        let (t1, w1, v1) = (d.coord(crank), d.speed(crank), d.speed(slider));
        let (w_mid, v_mid) = (0.5 * (w0 + w1), 0.5 * (v0 + v1));
        let t_mid = t0 + 0.5 * h * w_mid;
        // The midpoint rule's own O(h²) speed-error bound over this step:
        // (h·ω)²·|x‴| with |x‴| ≤ r/(1 − (r/L)²) (the latch's derivation).
        let ws = w0.abs().max(w1.abs());
        let bound = (h * ws) * (h * ws) * r / (1.0 - (r / l) * (r / l));
        let off_mid = (v_mid - analytic_j(t_mid, r, l) * w_mid).abs();
        worst_mid = worst_mid.max(off_mid);
        assert!(
            off_mid <= bound + 1e-11 * (1.0 + v1.abs() + r * ws),
            "step {i}: midpoint slider speed {v_mid} against dx/dθ·ω {} \
             (error {off_mid}, O(h²) bound {bound})",
            analytic_j(t_mid, r, l) * w_mid
        );
        // End speeds satisfy the same relation to the endpoint rule's error:
        // θ moves h·ω within the step, so J(θ_end) is one more O(h·ω) away —
        // the latch's 16× family covers it with margin (measured below).
        let off_end = (v1 - analytic_j(t1, r, l) * w1).abs();
        worst_end = worst_end.max(off_end);
        assert!(
            off_end <= 16.0 * bound + 1e-11 * (1.0 + v1.abs() + r * ws),
            "step {i}: end slider speed {v1} against dx/dθ·ω {} (error {off_end})",
            analytic_j(t1, r, l) * w1
        );
    }
    // Both bounds are the theory's, with the measured errors a tenth of them or
    // better — printed so a future loosening is visible in the output.
    eprintln!(
        "slider-speed errors at h=1/60: worst midpoint {worst_mid:.3e} m/s, worst end {worst_end:.3e} m/s"
    );
    assert!(closes(&d) < 1e-10, "ledger {}", closes(&d));
}
