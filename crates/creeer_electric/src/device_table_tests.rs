//! The catalogue as data: the shipped rows keep the numbers the code presets had, and a
//! row no code names loads and steps (LAWS law 2's made-up-device test).

use crate::{Circuit, DeviceTable, GROUND};

/// Bit-exact, so a changed digit in `data/electric/devices.ron` fails here instead of
/// moving a validation number by stealth.
fn same(a: f64, b: f64) {
    assert_eq!(a.to_bits(), b.to_bits(), "{a} vs {b}");
}

#[test]
fn the_shipped_rows_are_the_old_code_presets() {
    let t = DeviceTable::reference();
    let d = t.diode("N4148").expect("the shipped 1N4148 row");
    same(d.saturation, 2.682e-9);
    same(d.emission, 1.836);
    same(d.series, 0.5664);
    same(d.light, 0.0);
    let d = t.diode("N4007").expect("the shipped N4007 row");
    same(d.saturation, 7.03e-9);
    same(d.emission, 1.8);
    same(d.series, 0.034);
    let led = t.diode("RED_LED").expect("the shipped RED_LED row");
    same(led.saturation, 1.0e-18);
    same(led.emission, 1.95);
    same(led.series, 2.0);
    same(led.light, 0.2);

    let li = t
        .battery("li_ion_18650")
        .expect("the shipped li_ion_18650 row");
    same(li.capacity, 11520.0);
    same(li.r0, 0.045);
    same(li.r1, 0.020);
    same(li.c1, 1000.0);
    same(li.available, 0.9);
    same(li.rate, 2.0e-4);
    same(li.cutoff, 2.5);
    assert_eq!(li.ocv.points().len(), 14);
    same(li.ocv.points()[0].1, 2.50);
    same(li.ocv.points()[5].0, 0.20);
    same(li.ocv.points()[5].1, 3.56);
    same(li.ocv.points()[13].1, 4.19);

    let la = t
        .battery("lead_acid_12v_100ah")
        .expect("the shipped lead_acid_12v_100ah row");
    same(la.capacity, 360000.0);
    same(la.r0, 0.005);
    same(la.r1, 0.004);
    same(la.c1, 50000.0);
    same(la.available, 0.35);
    same(la.rate, 2.7e-4);
    same(la.cutoff, 10.5);
    assert_eq!(la.ocv.points().len(), 4);
    same(la.ocv.points()[2].1, 12.25);

    let kc = t.solar("KC200GT").expect("the shipped KC200GT row");
    same(kc.cells, 54.0);
    same(kc.short_circuit, 8.21);
    same(kc.open_circuit, 32.9);
    same(kc.current_coefficient, 0.0032);
    same(kc.voltage_coefficient, -0.1230);
    same(kc.ideality, 1.3);
    same(kc.series, 0.221);
    same(kc.parallel, 415.405);
    same(kc.area, 1.41075);

    let m = t
        .machine("SCOOTER_24V")
        .expect("the shipped SCOOTER_24V row");
    same(m.constant, 0.074);
    same(m.resistance, 0.25);
    same(m.inductance, 4.0e-4);
    same(m.inertia, 4.0e-4);
    same(m.friction, 2.0e-5);
}

/// Rows no shipped code names, in test-only catalogue text: the diode steps in a circuit,
/// and the other kinds come through with the numbers the text states.
#[test]
fn an_invented_device_row_loads_and_steps() {
    let text = r#"(
        diodes: [(name: "invented_diode", saturation: 1.0e-12, emission: 1.0, series: 1.0, light: 0.0)],
        batteries: [(
            name: "invented_cell", ocv: [(0.0, 3.0), (1.0, 4.0)], capacity: 3600.0,
            r0: 0.1, r1: 0.01, c1: 100.0, available: 0.5, rate: 1.0e-3, cutoff: 2.5,
        )],
        solar_modules: [(
            name: "invented_panel", cells: 12.0, short_circuit: 2.0, open_circuit: 7.2,
            current_coefficient: 0.001, voltage_coefficient: -0.03, ideality: 1.1,
            series: 0.1, parallel: 200.0, area: 0.5,
        )],
        machines: [(
            name: "invented_motor", constant: 0.05, resistance: 0.5, inductance: 1.0e-3,
            inertia: 2.0e-4, friction: 1.0e-5,
        )],
    )"#;
    let t = DeviceTable::parse(text).expect("the invented rows parse");
    let cell = t.battery("invented_cell").expect("the invented cell");
    same(cell.capacity, 3600.0);
    same(cell.open_circuit(0.5), 3.5);
    same(
        t.solar("invented_panel").expect("the invented panel").area,
        0.5,
    );
    same(
        t.machine("invented_motor")
            .expect("the invented motor")
            .constant,
        0.05,
    );

    // 5 V through 1 kΩ into a junction with I_s = 1 pA, n = 1: about 0.56 V across it at
    // about 4.4 mA (V = I·(1000 + 1) + V_T·ln(1 + I/I_s), V_T = 25.3 mV at 293 K).
    let diode = t.diode("invented_diode").expect("the invented diode");
    let mut c = Circuit::new();
    let (top, mid) = (c.node(), c.node());
    c.voltage_source(top, GROUND, 5.0);
    c.resistor(top, mid, 1000.0);
    let junction = c.diode(mid, GROUND, diode);
    let report = c.step(1.0 / 60.0);
    assert_eq!(report.unconverged, 0);
    let i = c.current(junction);
    assert!((0.004..0.005).contains(&i), "{i} A");
    assert!(
        (0.50..0.65).contains(&c.voltage(mid)),
        "{} V",
        c.voltage(mid)
    );

    // An unknown field and a repeated name are load errors, not silent defaults.
    let bogus = text.replace("light: 0.0", "light: 0.0, bogus: 1.0");
    assert!(DeviceTable::parse(&bogus).is_err());
    let shared = text.replace("name: \"invented_panel\"", "name: \"invented_cell\"");
    // A battery and a solar module may share a name; two diodes may not.
    assert!(DeviceTable::parse(&shared).is_ok());
    let two_diodes = r#"(
        diodes: [
            (name: "twice", saturation: 1.0e-12, emission: 1.0, series: 1.0, light: 0.0),
            (name: "twice", saturation: 2.0e-12, emission: 1.0, series: 1.0, light: 0.0),
        ],
        batteries: [], solar_modules: [], machines: [],
    )"#;
    assert!(DeviceTable::parse(two_diodes).is_err());
}
