//! Regression tests for REVIEW.md (22:42) round 1: the share = 1 / k = 0 battery corner,
//! the rebuilt-island (first-linearisation) series-less diode, and the capacitor guard.
//! Each fails on `beb182bf` for the reason its doc comment states (the two positive
//! controls — share = 1 with k > 0, and C = 0 — already pass there and pin the behaviour
//! the fixes must preserve).

use crate::*;
use creeer_math::det;

const TICK: f64 = 1.0 / 60.0;

/// Bisection root of V = I·R + n·V_T·ln(1 + I/I_s) at 293.15 K (the M1 test's method).
fn bisect_current(volts: f64, r: f64, model: &Diode) -> f64 {
    let nvt = model.emission * devices::K_OVER_Q * 293.15;
    let drop = |i: f64| i * r + nvt * det::ln(1.0 + i / model.saturation);
    let (mut lo, mut hi) = (0.0, volts / r);
    for _ in 0..200 {
        let m = 0.5 * (lo + hi);
        if drop(m) > volts { hi = m } else { lo = m }
    }
    lo
}

/// Review blocker 1: a hand-built battery with available share 1 and rate k = 0. Both
/// values pass the add/table guards, but λ = 0·(1/1 + 1/0) = NaN in `wells()`, so the
/// k = 0 limit never fires and the levels go NaN forever. On `beb182bf`: level, stored
/// and the ledger totals are NaN after the first 1 s step.
#[test]
fn battery_with_available_one_and_zero_rate_steps_finite() {
    let shipped = DeviceTable::reference()
        .battery("li_ion_18650")
        .expect("the shipped li_ion_18650 row");
    for rate in [0.0, shipped.rate] {
        let mut model = shipped.clone();
        model.available = 1.0;
        model.rate = rate;
        let mut c = Circuit::new();
        let plus = c.node();
        let cell = c.battery(plus, GROUND, model.clone());
        c.add(Kind::CurrentSource(0.64), plus, GROUND);
        let mut delivered = 0.0;
        for _ in 0..3 {
            c.step(1.0);
            delivered += 0.64;
            let level = c.level(cell);
            assert!(level.is_finite(), "k = {rate}: level {level}");
            assert!((0.0..=1.0).contains(&level), "k = {rate}: level {level}");
            assert!(c.stored().is_finite(), "k = {rate}: stored {}", c.stored());
            let (s, d, e, i) = c.ledger().totals();
            assert!(
                s.is_finite() && d.is_finite() && e.is_finite() && i.is_finite(),
                "k = {rate}: ledger supplied {s}, dissipated {d}, exported {e}, imported {i}"
            );
        }
        assert!(
            delivered <= model.capacity,
            "delivered {delivered} C > capacity {} C",
            model.capacity
        );
        // No saturation engaged here: the wells' drop is exactly the delivered charge.
        let from_wells = (1.0 - c.level(cell)) * model.capacity;
        assert!(
            (from_wells - delivered).abs() < 1e-3,
            "k = {rate}: wells lost {from_wells} C, wires delivered {delivered} C"
        );
    }
}

/// Review blocker 2: a series-less diode added to an already-energised node. Adding it
/// rebuilds the island, whose start iterate is seeded from the stored (live) node
/// voltages, and the first linearisation evaluates the exponential there unguarded:
/// at a settled 24 V the crawl never converges (60 iterations, unconverged, held
/// forever although a ~47 mA solution exists); at 48 V the exponential overflows to a
/// NaN companion and the LU panics. Both must converge against the divider's
/// Thevenin equivalent (V_th = settled mid, R_th = 500 Ω).
#[test]
fn series_less_diode_added_to_an_energised_node_converges() {
    let mut model = DeviceTable::reference()
        .diode("N4148")
        .expect("the shipped 1N4148 row");
    model.series = 0.0;
    for settled in [24.0, 48.0] {
        let mut c = Circuit::new();
        let (top, mid) = (c.node(), c.node());
        c.voltage_source(top, GROUND, 2.0 * settled);
        c.resistor(top, mid, 1000.0);
        c.resistor(mid, GROUND, 1000.0);
        for _ in 0..40 {
            assert_eq!(c.step(TICK).unconverged, 0, "settling at {settled} V");
        }
        assert!(
            (c.voltage(mid) - settled).abs() < 1e-6,
            "settled mid {} V",
            c.voltage(mid)
        );
        let diode = c.diode(mid, GROUND, model);
        let report = c.step(TICK);
        assert_eq!(report.unconverged, 0, "settled {settled} V: {report:?}");
        assert!(
            report.iterations < 60,
            "settled {settled} V: {} iterations",
            report.iterations
        );
        let expected = bisect_current(settled, 500.0, &model);
        let got = c.current(diode);
        assert!(
            (got / expected - 1.0).abs() < 1e-9,
            "settled {settled} V: {got} A vs bisection {expected} A"
        );
        let nvt = model.emission * devices::K_OVER_Q * 293.15;
        let v_diode = nvt * det::ln(1.0 + expected / model.saturation);
        assert!(
            (c.voltage(mid) - v_diode).abs() < 1e-6,
            "settled {settled} V: mid {} V vs solution {v_diode} V",
            c.voltage(mid)
        );
        let (s, d, e, i) = c.ledger().totals();
        assert!(
            s.is_finite() && d.is_finite() && e.is_finite() && i.is_finite(),
            "settled {settled} V: ledger supplied {s}, dissipated {d}, exported {e}, imported {i}"
        );
        let rel = c.ledger().relative_imbalance(c.stored());
        assert!(rel < 1e-9, "settled {settled} V: imbalance {rel:e}");
    }
}

/// Review minor: negative capacitance stamps as an active element (negative stored
/// energy). It must be refused by name at `add`, in the Resistor test's pattern.
#[test]
#[should_panic(expected = "a capacitor needs capacitance")]
fn capacitor_with_negative_capacitance_is_refused_at_add() {
    let mut c = Circuit::new();
    let (a, b) = (c.node(), c.node());
    c.capacitor(a, b, -1.0e-3);
}

/// Positive control: C = 0 is the open-circuit limit — no stamp divides by C (the
/// conductance is C·a₀/h = 0), it steps finite, carries no current and holds nothing.
#[test]
fn capacitor_with_zero_capacitance_is_the_open_circuit_limit() {
    let mut c = Circuit::new();
    let (top, mid) = (c.node(), c.node());
    c.voltage_source(top, GROUND, 10.0);
    c.resistor(top, mid, 1000.0);
    let cap = c.capacitor(mid, GROUND, 0.0);
    let report = c.step(TICK);
    assert_eq!(report.unconverged, 0);
    assert_eq!(c.current(cap), 0.0);
    assert!(c.voltage(mid).is_finite(), "{}", c.voltage(mid));
    assert_eq!(c.stored(), 0.0);
}
