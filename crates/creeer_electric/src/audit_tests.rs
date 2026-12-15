//! Regression tests for the confirmed electric findings in `docs/audits/audit-electric.md`:
//! B1 (battery overcharge), B3 (grid booking an undeliverable load), M1 (series-less diode),
//! M2 (unconverged steps booked anyway) and M3 (zeros the stepper divides by). Each test
//! fails on the audited base for the reason its doc comment states.

use crate::*;
use creeer_math::det;
use creeer_math::sparse::Complex;

const TICK: f64 = 1.0 / 60.0;

fn cx(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

/// B1: a full 18650 (3.2 Ah) charged at 3.2 A for an hour must stay at level 1 (its wells
/// saturate, the excess power becoming heat, never negative), and must afterwards deliver
/// no more than its 3.2 Ah nameplate. Today the wells climb to level 2.000 and it
/// delivers about 6.3 Ah.
#[test]
fn battery_overcharge_gains_no_charge() {
    let model = DeviceTable::reference()
        .battery("li_ion_18650")
        .expect("the shipped li_ion_18650 row");
    let mut c = Circuit::new();
    let plus = c.node();
    let cell = c.battery(plus, GROUND, model);
    // Charging-positive: a current source flowing ground -> plus pushes 3.2 A into the
    // battery's plus terminal (its branch current a->b is then +3.2 A).
    let source = c.add(Kind::CurrentSource(-3.2), plus, GROUND);
    for step in 0..3600 {
        let report = c.step(1.0);
        assert_eq!(report.unconverged, 0, "charge step {step}");
        let heat = c.take_heat(cell);
        assert!(heat >= 0.0, "step {step}: heat {heat} J");
        let level = c.level(cell);
        assert!(
            (0.0..=1.0 + 1e-12).contains(&level),
            "step {step}: level {level}"
        );
    }
    assert!((c.level(cell) - 1.0).abs() < 1e-9, "{}", c.level(cell));
    // Discharge at 0.2C to the protection cutoff: at most the nameplate charge.
    c.set_source(source, 0.64);
    let mut delivered = 0.0;
    while c.closed(cell) {
        c.step(1.0);
        delivered += 0.64;
        assert!(c.take_heat(cell) >= 0.0, "negative heat while discharging");
        assert!(delivered < 4.0 * 3600.0, "the cutoff never came");
    }
    let ah = delivered / 3600.0;
    assert!(ah <= 3.2 + 0.01, "delivered {ah} Ah from a 3.2 Ah cell");
    assert!(ah > 2.9, "delivered only {ah} Ah");
}

/// B3: 1 MW demanded through a 0.5 Ω/phase line from an ideal 400 V (LL) source.
#[test]
fn constant_power_load_beyond_max_transfer_is_not_booked() {
    let mut g = Grid::new(50.0);
    let (a, b) = (g.bus(), g.bus());
    g.add(Branch::Source {
        a,
        emf: cx(400.0, 0.0),
        z: cx(0.0, 0.0),
    });
    g.add(Branch::Line {
        a,
        b,
        z: cx(0.5, 0.0),
    });
    g.add(Branch::Load {
        a: b,
        power: cx(1.0e6, 0.0),
    });
    let before = g.ledger().totals();
    let report = g.step(TICK);
    assert!(!report.converged, "{report:?}");
    assert_eq!(g.ledger().totals(), before, "nothing may be booked");
    assert_eq!(g.stored(), 0.0);
    let (ll, _) = g.voltage(b);
    assert!(ll <= 400.0 + 1e-9, "bus LL voltage {ll} V");
    // Holding state means the next tick retries from the same point, still booking nothing.
    let retry = g.step(TICK);
    assert!(!retry.converged, "{retry:?}");
    assert_eq!(g.ledger().totals(), before);
}

/// M1: a series-less (ideal junction) 1N4148 through 1 kΩ at 5 V and 48 V. Today the 48 V
/// case panics in the LU and the 5 V case books ~1e11 J from an unconverged iterate.
#[test]
fn ideal_diode_converges() {
    let shipped = DeviceTable::reference()
        .diode("N4148")
        .expect("the shipped 1N4148 row");
    for volts in [5.0, 48.0] {
        let mut model = shipped;
        model.series = 0.0;
        let mut c = Circuit::new();
        let (top, mid) = (c.node(), c.node());
        c.voltage_source(top, GROUND, volts);
        c.resistor(top, mid, 1000.0);
        let diode = c.diode(mid, GROUND, model);
        let report = c.step(TICK);
        assert_eq!(report.unconverged, 0, "{volts} V");
        // Bisection root of V = I*R + n*V_T*ln(1 + I/I_s) at 293.15 K.
        let nvt = model.emission * devices::K_OVER_Q * 293.15;
        let drop = |i: f64| i * 1000.0 + nvt * det::ln(1.0 + i / model.saturation);
        let (mut lo, mut hi) = (0.0, volts / 1000.0);
        for _ in 0..200 {
            let m = 0.5 * (lo + hi);
            if drop(m) > volts { hi = m } else { lo = m }
        }
        let i = c.current(diode);
        assert!(
            (i / lo - 1.0).abs() < 1e-9,
            "{volts} V: {i} A vs bisection {lo} A"
        );
        let rel = c.ledger().relative_imbalance(c.stored());
        assert!(rel < 1e-9, "{volts} V: ledger imbalance {rel:e}");
    }
}

/// M2: an ideal voltage source directly across a series-less diode has no finite solution
/// (the exponential wants unbounded current), so Newton cannot converge. The step must
/// then change no component state and book no energy. Today it panics in the LU.
#[test]
fn unconverged_step_changes_no_state_and_books_no_energy() {
    let mut model = DeviceTable::reference()
        .diode("N4148")
        .expect("the shipped 1N4148 row");
    model.series = 0.0;
    let mut c = Circuit::new();
    let top = c.node();
    c.voltage_source(top, GROUND, 48.0);
    let diode = c.diode(top, GROUND, model);
    let before = c.ledger().totals();
    for _ in 0..2 {
        let report = c.step(TICK);
        assert_eq!(report.unconverged, 1, "{report:?}");
        assert_eq!(c.ledger().totals(), before);
        assert_eq!(c.stored(), 0.0);
        assert_eq!(c.voltage(top), 0.0, "the previous (held) voltage stands");
        assert_eq!(c.current(diode), 0.0);
    }
    assert_eq!(c.take_heat(diode), 0.0);
}

/// M3 (table): a solar row with R_s = 0 is stamped as 1/R_s by the stepper, so it must be
/// refused at load. Today it loads `Ok` and panics the tick.
#[test]
fn solar_module_with_zero_series_is_refused_at_load() {
    let text = r#"(
        diodes: [], batteries: [], machines: [],
        electrolyzers: [], induction_motors: [],
        solar_modules: [(
            name: "zero_series_panel", cells: 54.0, short_circuit: 8.21,
            open_circuit: 32.9, current_coefficient: 0.0032,
            voltage_coefficient: -0.1230, ideality: 1.3, series: 0.0,
            parallel: 415.405, area: 1.41075,
        )],
    )"#;
    let err = DeviceTable::parse(text).expect_err("R_s = 0 must be refused");
    assert!(err.contains("zero_series_panel"), "{err}");
    assert!(err.contains("R_s > 0"), "{err}");
}

/// M3 (table): a battery row with rate k = 0 divides by zero in the well equations. The
/// catalogue must refuse it; a hand-built pub-struct battery with k = 0 must still step
/// finite (the k -> 0 limit has constant head). Today the table loads it and the wells
/// go NaN forever.
#[test]
fn battery_with_zero_rate_is_refused_or_steps_finite() {
    let text = r#"(
        diodes: [], solar_modules: [], machines: [],
        electrolyzers: [], induction_motors: [],
        batteries: [(
            name: "zero_rate_cell", ocv: [(0.0, 3.0), (1.0, 4.0)], capacity: 3600.0,
            r0: 0.1, r1: 0.01, c1: 100.0, available: 0.5, rate: 0.0, cutoff: 2.5,
            reconnect: 0.05,
        )],
    )"#;
    let err = DeviceTable::parse(text).expect_err("k = 0 must be refused");
    assert!(err.contains("zero_rate_cell"), "{err}");
    assert!(err.contains("k > 0"), "{err}");

    let mut model = DeviceTable::reference()
        .battery("li_ion_18650")
        .expect("the shipped li_ion_18650 row");
    model.rate = 0.0;
    let mut c = Circuit::new();
    let plus = c.node();
    let cell = c.battery(plus, GROUND, model);
    c.add(Kind::CurrentSource(0.64), plus, GROUND);
    for _ in 0..10 {
        c.step(1.0);
        let level = c.level(cell);
        assert!(level.is_finite(), "level {level}");
        assert!((0.0..=1.0).contains(&level), "level {level}");
    }
}

/// M3 (table): a machine row with neither inertia nor friction divides by zero in its
/// rotor equation. Either one alone is lawful (the other term carries the rotor).
#[test]
fn machine_row_with_no_inertia_and_no_friction_is_refused() {
    let row = |inertia: f64, friction: f64| {
        format!(
            r#"(
                diodes: [], batteries: [], solar_modules: [],
                electrolyzers: [], induction_motors: [],
                machines: [(
                    name: "m", constant: 0.05, resistance: 0.5, inductance: 1.0e-3,
                    inertia: {inertia}, friction: {friction},
                )],
            )"#
        )
    };
    let err = DeviceTable::parse(&row(0.0, 0.0)).expect_err("J = b = 0 must be refused");
    assert!(err.contains("inertia"), "{err}");
    assert!(
        DeviceTable::parse(&row(0.0, 1.0e-5)).is_ok(),
        "friction alone"
    );
    assert!(
        DeviceTable::parse(&row(2.0e-4, 0.0)).is_ok(),
        "inertia alone"
    );
}

/// M3 (pub structs): a 0 Ω resistor is a division by zero in the conductance stamp.
#[test]
#[should_panic(expected = "needs resistance R > 0")]
fn resistor_with_zero_resistance_is_refused_at_add() {
    let mut c = Circuit::new();
    let (a, b) = (c.node(), c.node());
    c.resistor(a, b, 0.0);
}

/// M3 (pub structs): a 0 H inductor divides by zero in its stamp and current law.
#[test]
#[should_panic(expected = "needs inductance L > 0")]
fn inductor_with_zero_inductance_is_refused_at_add() {
    let mut c = Circuit::new();
    let (a, b) = (c.node(), c.node());
    c.inductor(a, b, 0.0);
}

/// M3 (pub structs): an electrolyser with ohmic resistance 0 divides by it in the stamp.
#[test]
#[should_panic(expected = "needs ohmic resistance")]
fn electrolyzer_with_zero_ohmic_is_refused_at_add() {
    let mut c = Circuit::new();
    let top = c.node();
    let model = Electrolyzer {
        ohmic: 0.0,
        ..Electrolyzer::ALKALINE_CELL
    };
    c.electrolyzer(top, GROUND, model);
}

/// M3 (pub structs): a solar module built by hand with R_s = 0 (bypassing the table).
#[test]
#[should_panic(expected = "needs series resistance R_s > 0")]
fn solar_module_with_zero_series_panics_at_add() {
    let mut model = DeviceTable::reference()
        .solar("KC200GT")
        .expect("the shipped KC200GT row");
    model.series = 0.0;
    let mut c = Circuit::new();
    let plus = c.node();
    c.solar(plus, GROUND, model);
}

/// M3 (pub structs): stepping by dt = 0 divides by dt in every dynamic stamp.
#[test]
#[should_panic(expected = "needs dt > 0")]
fn circuit_step_with_zero_dt_panics() {
    let mut c = Circuit::new();
    let top = c.node();
    c.voltage_source(top, GROUND, 5.0);
    c.resistor(top, GROUND, 10.0);
    c.step(0.0);
}

/// M3 (pub structs): the same for a grid step.
#[test]
#[should_panic(expected = "needs h > 0")]
fn grid_step_with_zero_dt_panics() {
    let mut g = Grid::new(50.0);
    g.step(0.0);
}

/// M3 (pub structs): a machine with J = b = 0 stepped on its own (no shaft) divides by
/// zero in the rotor equation; the panic must say so, not blame the matrix.
#[test]
#[should_panic(expected = "inertia or friction")]
fn machine_rotor_with_no_inertia_and_no_friction_panics_when_stepped_alone() {
    let mut model = DeviceTable::reference()
        .machine("SCOOTER_24V")
        .expect("the shipped SCOOTER_24V row");
    model.inertia = 0.0;
    model.friction = 0.0;
    let mut c = Circuit::new();
    let plus = c.node();
    c.voltage_source(plus, GROUND, 24.0);
    c.machine(plus, GROUND, model);
    c.step(TICK);
}

/// M3 (pub structs): the same machine on a drivetrain is lawful — its speed comes from
/// the shaft, the shipped powerhouse generator's case — and must step fine.
#[test]
fn machine_with_no_inertia_or_friction_steps_on_a_shaft() {
    let mut model = DeviceTable::reference()
        .machine("SCOOTER_24V")
        .expect("the shipped SCOOTER_24V row");
    model.inertia = 0.0;
    model.friction = 0.0;
    let mut c = Circuit::new();
    let plus = c.node();
    c.voltage_source(plus, GROUND, 24.0);
    let machine = c.machine(plus, GROUND, model);
    c.set_shaft(
        machine,
        Some(Shaft {
            speed: 0.0,
            free: 0.0,
            mobility: 0.0,
        }),
    );
    let report = c.step(TICK);
    assert_eq!(report.unconverged, 0);
    assert!(c.level(machine).is_finite());
}

/// M3 (solar extremes): the KC200GT's V_oc(T) fit crosses zero near 566 K; beyond it the
/// today-code gives I0 < 0 (negative diode slope, NaN limiter critical), and at 0 K the
/// thermal voltage is 0 (0 * inf). Both ends must stay finite and generating into a load.
#[test]
fn solar_at_extreme_temperatures_stays_finite() {
    let kc = DeviceTable::reference()
        .solar("KC200GT")
        .expect("the shipped KC200GT row");
    for kelvin in [600.0, 0.0] {
        let (ipv, i0) = kc.sources(1000.0, kelvin);
        assert!(ipv.is_finite() && ipv >= 0.0, "{kelvin} K: I_pv {ipv}");
        assert!(i0.is_finite() && i0 > 0.0, "{kelvin} K: I0 {i0}");
        assert!(kc.thermal_voltage(kelvin) > 0.0, "{kelvin} K: a*N*Vt");
        let mut c = Circuit::new();
        let plus = c.node();
        let module = c.solar(plus, GROUND, kc);
        c.set_irradiance(module, 1000.0);
        c.set_temperature(module, kelvin);
        c.resistor(plus, GROUND, 10.0);
        for _ in 0..10 {
            let report = c.step(TICK);
            assert_eq!(report.unconverged, 0, "{kelvin} K");
        }
        let supplied = -c.current(module);
        assert!(
            supplied.is_finite() && supplied > 0.0,
            "{kelvin} K: {supplied} A"
        );
        assert!(
            c.voltage(plus).is_finite(),
            "{kelvin} K: {} V",
            c.voltage(plus)
        );
        let rel = c.ledger().relative_imbalance(c.stored());
        assert!(rel < 1e-9, "{kelvin} K: ledger imbalance {rel:e}");
    }
}
