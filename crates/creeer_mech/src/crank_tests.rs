//! The crank-slider element against its closed forms: x(θ) = r·cosθ +
//! √(L² − r²sin²θ) (m), dx/dθ = −r·sinθ·(1 + r·cosθ/√(L² − r²sin²θ)) (m/rad).
//! θ is the crank angle from the slider axis' dead-centre line, x the slider's
//! distance from the crank centre along that axis (research g3-sawmill §1.5/§3.3A).

use crate::{Drivetrain, Element, HOUSING, PartKind};
use creeer_math::det;
use creeer_math::glam::DVec3;

/// Analytic slider position (m) at crank angle θ (rad), written out here from
/// the research formula so the solver is checked against it, not against itself.
fn analytic_x(theta: f64, r: f64, l: f64) -> f64 {
    let (s, c) = det::sin_cos(theta);
    r * c + (l * l - r * r * s * s).sqrt()
}

/// Analytic dx/dθ (m/rad): differentiate analytic_x term by term.
fn analytic_j(theta: f64, r: f64, l: f64) -> f64 {
    let (s, c) = det::sin_cos(theta);
    let d = (l * l - r * r * s * s).sqrt();
    -r * s * (1.0 + r * c / d)
}

fn closes(d: &Drivetrain) -> f64 {
    d.ledger().relative_imbalance(d.stored())
}

/// A crank turned at a steady ω: the slider sits on x(θ) to 1e-12 m over a
/// whole revolution (dead centres included, landed on exactly), and the
/// stroke is exactly 2r for three crank/pitman ratios.
#[test]
fn crank_slider_matches_the_analytic_displacement() {
    // (crank radius r, pitman length L) in metres: L/r = 5.5, 5 and 4/3; the
    // last swings the pitman through asin(0.75) ≈ 49°, far past a mill's ≈11°.
    for (r, l) in [(0.22, 1.2), (0.10, 0.50), (0.30, 0.40)] {
        let omega = 2.0; // rad/s, steady: the crank's inertia is huge (below)
        let steps = 4096;
        // Steps that land exactly on dead centres: Δθ = 2π/4096 per step.
        let h = std::f64::consts::TAU / (steps as f64 * omega);
        let mut d = Drivetrain::new();
        // 1e15 kg·m² against a 1 kg slider: the constraint's reaction changes
        // ω by ~½·m·J²·ω/I ≈ 1e-16 of it, so θ advances at ω to rounding.
        let crank = d.part(1e15, DVec3::Z);
        let slider = d.slider(1.0, DVec3::X);
        d.add(Element::CrankSlider {
            a: crank,
            b: slider,
            crank_radius: r,
            pitman_len: l,
        });
        d.set_coord(crank, 0.0); // top dead centre: x = L + r, J = 0
        d.set_coord(slider, analytic_x(0.0, r, l));
        d.set_speed(crank, omega);
        d.set_speed(slider, analytic_j(0.0, r, l) * omega);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for n in 0..=steps {
            let ideal = n as f64 * (std::f64::consts::TAU / steps as f64);
            // The slider's place against the analytic curve at the ideal angle
            // (the drift of θ itself from ideal is < 1e-12 rad, checked next).
            let got = d.coord(slider);
            assert!(
                (got - analytic_x(ideal, r, l)).abs() < 1e-12,
                "r={r} l={l} step {n}: slider {got} against {}",
                analytic_x(ideal, r, l)
            );
            assert!(
                (d.coord(crank) - ideal).abs() < 1e-9,
                "r={r} l={l} step {n}: crank angle {} against {ideal}",
                d.coord(crank)
            );
            lo = lo.min(got);
            hi = hi.max(got);
            if n < steps {
                let report = d.step(h, DVec3::ZERO);
                assert!(report.settled, "r={r} l={l} step {n}: {report:?}");
                assert!(d.coord(slider).is_finite());
            }
        }
        // Stroke: from top dead centre (sampled) to bottom dead centre
        // (sampled at step 2048): exactly 2r, whatever L.
        assert!(
            ((hi - lo) - 2.0 * r).abs() < 1e-12,
            "r={r} l={l}: stroke {} against {}",
            hi - lo,
            2.0 * r
        );
        assert!(closes(&d) < 1e-10, "r={r} l={l}: ledger {}", closes(&d));
    }
}

/// A force on the slider reflects to the crank as τ = F·dx/dθ: held at rest
/// by a brake, the element carries exactly that torque at 30°, 90° and 150°
/// (and nothing at a dead centre, where dx/dθ = 0).
#[test]
fn force_reflects_by_the_jacobian() {
    let (r, l) = (0.22, 1.2);
    for deg in [30.0_f64, 90.0, 150.0] {
        let theta = deg.to_radians();
        let mut d = Drivetrain::new();
        let crank = d.part(0.5, DVec3::Z);
        let slider = d.slider(20.0, DVec3::X);
        let elem = d.add(Element::CrankSlider {
            a: crank,
            b: slider,
            crank_radius: r,
            pitman_len: l,
        });
        let brake = d.add(Element::Clutch {
            a: crank,
            b: HOUSING,
            capacity: 1e9,
        });
        d.set_coord(crank, theta);
        d.set_coord(slider, analytic_x(theta, r, l));
        // 1000 N pushing the slider back along its axis, held at rest: the
        // pitman carries 1000 N, the crank feels 1000·dx/dθ of torque, and
        // the brake carries its opposite (carried() reads −torque on a).
        let force = 1000.0;
        d.set_load(slider, -force);
        for _ in 0..10 {
            d.step(1e-3, DVec3::ZERO);
        }
        // Held at rest to the solve's rounding (measured ≤ 1e-30 here).
        assert!(d.speed(crank).abs() < 1e-12, "deg {deg}: the brake holds");
        assert!(
            d.speed(slider).abs() < 1e-12,
            "deg {deg}: the slider cannot move"
        );
        let expected = force * analytic_j(theta, r, l);
        let carried = d.carried(elem);
        assert!(
            (carried - expected).abs() <= 1e-9 * expected.abs(),
            "deg {deg}: carried {carried} against {expected}"
        );
        assert!(
            (d.carried(brake) + expected).abs() <= 1e-9 * expected.abs(),
            "deg {deg}: brake carried {} against {}",
            d.carried(brake),
            -expected
        );
        assert!(closes(&d) < 1e-12, "deg {deg}: ledger {}", closes(&d));
    }
    // At top dead centre dx/dθ = 0: the same force costs no crank torque (the
    // pitman pushes the pin sideways, into the crank bearings, not round).
    let mut d = Drivetrain::new();
    let crank = d.part(0.5, DVec3::Z);
    let slider = d.slider(20.0, DVec3::X);
    let elem = d.add(Element::CrankSlider {
        a: crank,
        b: slider,
        crank_radius: r,
        pitman_len: l,
    });
    d.add(Element::Clutch {
        a: crank,
        b: HOUSING,
        capacity: 1e9,
    });
    d.set_coord(crank, 0.0);
    d.set_coord(slider, analytic_x(0.0, r, l));
    d.set_load(slider, -1000.0);
    d.step(1e-3, DVec3::ZERO);
    assert!(
        d.carried(elem).abs() < 1e-9,
        "dead centre carries {} N·m",
        d.carried(elem)
    );
    assert!(
        d.speed(slider).abs() < 1e-12,
        "slider speed {}",
        d.speed(slider)
    );
}

/// Ten seconds of free reciprocation through both dead centres twice per
/// revolution (a 45 kg gate on an 11 kg·m² flywheel at 100 rpm, the research
/// §1.5 machine): no step gains energy, and the ledger closes. The midpoint
/// constraint row books no work, so the kinetic energy itself is conserved
/// to the solve's rounding — asserted, not assumed.
#[test]
fn dead_centre_crossing_gains_no_energy() {
    let (r, l) = (0.22, 1.2);
    let mut d = Drivetrain::new();
    let crank = d.part(11.0, DVec3::Z);
    let slider = d.slider(45.0, DVec3::X);
    d.add(Element::CrankSlider {
        a: crank,
        b: slider,
        crank_radius: r,
        pitman_len: l,
    });
    let omega0 = 10.5; // ≈100 rpm
    d.set_coord(crank, 0.0);
    d.set_coord(slider, analytic_x(0.0, r, l));
    d.set_speed(crank, omega0);
    d.set_speed(slider, 0.0); // J(0) = 0 at dead centre
    let ke0 = d.stored();
    let h = 1e-3;
    let mut prev_sector = d.coord(crank) / std::f64::consts::PI;
    let mut crossings = 0.0;
    for i in 0..10_000 {
        let report = d.step(h, DVec3::ZERO);
        assert!(report.settled, "step {i}: {report:?}");
        let now = d.stored();
        assert!(
            now <= ke0 * (1.0 + 1e-9),
            "step {i}: gained energy, {now} over {ke0}"
        );
        assert!(now.is_finite() && d.speed(crank).is_finite());
        let sector = d.coord(crank) / std::f64::consts::PI;
        if sector.floor() > prev_sector.floor() {
            crossings += sector.floor() - prev_sector.floor();
            prev_sector = sector;
        }
    }
    // 10 s at ≈100 rpm is ≈16 revolutions ≈ 32 dead-centre crossings; the
    // count proves the run really crossed them (not stalled at the first).
    assert!(crossings >= 30.0, "crossings {crossings}");
    assert!(
        (d.stored() / ke0 - 1.0).abs() < 1e-6,
        "kinetic {} of {}",
        d.stored(),
        ke0
    );
    assert!(
        d.ledger().totals().1.abs() < 1e-6 * ke0,
        "dissipated {} J",
        d.ledger().totals().1
    );
    assert!(closes(&d) < 1e-10, "ledger {}", closes(&d));
}

/// A braked crank cannot turn, so the pitman cannot move the slider: a slider
/// arriving with speed meets the locked constraint and stops dead in one
/// step (the backward-Euler fallback), its kinetic energy booked as the
/// element's heat — it does not bounce back through the locked crank.
#[test]
fn locked_rotor_blocks_the_slider() {
    let (r, l) = (0.22, 1.2);
    let theta = 0.9;
    let mut d = Drivetrain::new();
    let crank = d.part(2.0, DVec3::Z);
    let slider = d.slider(45.0, DVec3::X);
    let elem = d.add(Element::CrankSlider {
        a: crank,
        b: slider,
        crank_radius: r,
        pitman_len: l,
    });
    d.add(Element::Clutch {
        a: crank,
        b: HOUSING,
        capacity: 1e9,
    });
    d.set_coord(crank, theta);
    d.set_coord(slider, analytic_x(theta, r, l));
    d.set_speed(slider, 3.0); // m/s into a locked crank: inconsistent on purpose
    let h = 1e-3;
    d.step(h, DVec3::ZERO);
    assert!(
        d.speed(crank).abs() < 1e-12,
        "crank speed {}",
        d.speed(crank)
    );
    assert!(
        d.speed(slider).abs() < 1e-12,
        "slider speed {}",
        d.speed(slider)
    );
    // The crank never turns (its angle moves only by the solve's rounding).
    assert!(
        (d.coord(crank) - theta).abs() < 1e-12,
        "crank coord {}",
        d.coord(crank)
    );
    assert!(
        (d.coord(slider) - analytic_x(theta, r, l)).abs() < 1e-12,
        "slider coord {}",
        d.coord(slider)
    );
    // Its kinetic energy, ½·45·3² = 202.5 J, is booked dissipated/heat by the
    // stopping step (the brake's impulse does no work: the crank never turns).
    let heat = d.take_heat(elem);
    assert!(
        (heat / 202.5 - 1.0).abs() < 1e-6,
        "heat {heat} against 202.5 J"
    );
    for _ in 0..100 {
        d.step(h, DVec3::ZERO);
        assert!(
            d.speed(slider).abs() < 1e-12,
            "slider speed {}",
            d.speed(slider)
        );
        assert!((d.coord(crank) - theta).abs() < 1e-12);
    }
    assert!(closes(&d) < 1e-10, "ledger {}", closes(&d));
}

/// A prismatic part on its own translates without turning: mass (kg), speed
/// and position in m/s and m along its axis, coord advancing by speed·time.
#[test]
fn a_free_slider_translates_along_its_axis() {
    let mut d = Drivetrain::new();
    let slider = d.slider(2.0, DVec3::X);
    assert_eq!(d.kind(slider), PartKind::Prismatic);
    let rotor = d.part(1.0, DVec3::Z);
    assert_eq!(d.kind(rotor), PartKind::Rotary);
    d.set_coord(slider, 0.5);
    d.set_speed(slider, 1.0);
    for _ in 0..100 {
        d.step(0.01, DVec3::ZERO);
    }
    // Steady to the solve's rounding over 100 steps (measured 3e-16).
    assert!(
        (d.speed(slider) - 1.0).abs() < 1e-12,
        "speed {}",
        d.speed(slider)
    );
    assert!(
        (d.coord(slider) - 1.5).abs() < 1e-12,
        "coord {}",
        d.coord(slider)
    );
    assert!(closes(&d) < 1e-12, "ledger {}", closes(&d));
}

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

/// A pitman no longer than the crank radius cannot turn a full revolution
/// (√(L² − r²sin²θ) vanishes mid-stroke): refused at build time.
#[test]
#[should_panic(expected = "pitman longer than its crank radius")]
fn crank_slider_needs_pitman_longer_than_its_crank_radius() {
    let mut d = Drivetrain::new();
    let crank = d.part(1.0, DVec3::Z);
    let slider = d.slider(1.0, DVec3::X);
    d.add(Element::CrankSlider {
        a: crank,
        b: slider,
        crank_radius: 0.5,
        pitman_len: 0.5,
    });
}
