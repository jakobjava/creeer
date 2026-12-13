//! Presets as data (audit row 57): the shipped water and methane keep the numbers
//! the old code constants carried, an invented fluid row flows through a pipe with
//! no code change, and an incomplete or unsound row is refused at load.

use super::gas::{GasKind, GasNetwork};
use super::{FluidPresets, LinkKind, Network, NodeKind};
use creeer_math::det;
use std::f64::consts::PI;

const G: f64 = 9.80665;

/// The shipped presets keep today's numbers, field for field: water at 20 °C
/// (IAPWS 998.21 kg/m3, 1.0016e-3 Pa·s, 293.15 K) and methane at 15 °C
/// (0.016043 kg/mol, 1.10e-5 Pa·s, 288.15 K).
#[test]
fn shipped_presets_keep_their_numbers() {
    let presets = FluidPresets::reference();
    let water = presets
        .liquid("water_20c")
        .expect("the shipped water preset");
    assert!(
        (water.density - 998.21).abs() < 1e-12,
        "density {}",
        water.density
    );
    assert!(
        (water.viscosity - 1.0016e-3).abs() < 1e-15,
        "viscosity {}",
        water.viscosity
    );
    assert!(
        (water.temperature - 293.15).abs() < 1e-12,
        "temperature {}",
        water.temperature
    );
    let methane = presets
        .gas("methane_15c")
        .expect("the shipped methane preset");
    assert!(
        (methane.molar_mass - 0.016043).abs() < 1e-15,
        "molar mass {}",
        methane.molar_mass
    );
    assert!(
        (methane.viscosity - 1.10e-5).abs() < 1e-18,
        "viscosity {}",
        methane.viscosity
    );
    assert!(
        (methane.temperature - 288.15).abs() < 1e-12,
        "temperature {}",
        methane.temperature
    );
    // Kinds stay apart: a gas id names no liquid, a liquid id no gas.
    assert!(presets.liquid("methane_15c").is_none());
    assert!(presets.gas("water_20c").is_none());
    assert!(presets.liquid("steam").is_none());
}

/// A fluid stated only in test text — its own density, viscosity and temperature —
/// loads and steps through pipes, liquid and gas alike, with no code change. The
/// liquid's flow is Hagen–Poiseuille at its own numbers, and the gas carries a
/// different flow than methane on the same line.
#[test]
fn an_invented_fluid_row_flows_with_no_code_change() {
    let text = r#"(
    liquids: [(id: "gloop", density: 850.0, viscosity: 0.05, temperature: 300.0)],
    gases: [(id: "argonish", molar_mass: 0.039948, viscosity: 2.2e-5, temperature: 300.0)],
)"#;
    let presets = FluidPresets::parse(text).expect("the invented presets parse");
    let gloop = presets.liquid("gloop").expect("the invented liquid");
    assert!(
        (gloop.density - 850.0).abs() < 1e-12,
        "density {}",
        gloop.density
    );
    assert!(
        (gloop.viscosity - 0.05).abs() < 1e-15,
        "viscosity {}",
        gloop.viscosity
    );
    assert!(
        (gloop.temperature - 300.0).abs() < 1e-12,
        "temperature {}",
        gloop.temperature
    );
    let mut net = Network::new(gloop, G);
    let (a, b) = (
        net.node(0.0, NodeKind::Reservoir, 0.1),
        net.node(0.0, NodeKind::Reservoir, 0.0),
    );
    let pipe = net.link(
        a,
        b,
        LinkKind::Pipe {
            length: 10.0,
            diameter: 0.005,
            roughness: 0.0,
            minor: 0.0,
            check: false,
        },
    );
    assert!(net.step(1.0).converged);
    // Hagen–Poiseuille, exactly, at the row's own density and viscosity:
    // Q = π·D⁴·ρ·g·Δh/(128·μ·L).
    let exact =
        PI * det::pow(0.005, 4.0) * gloop.density * G * 0.1 / (128.0 * gloop.viscosity * 10.0);
    let flow = net.links[pipe].flow;
    assert!(
        (flow / exact - 1.0).abs() < 1e-9,
        "invented liquid flow {flow}, Hagen–Poiseuille {exact}"
    );

    let argonish = presets.gas("argonish").expect("the invented gas");
    assert!(
        (argonish.molar_mass - 0.039948).abs() < 1e-15,
        "molar mass {}",
        argonish.molar_mass
    );
    // The same 100 km, 0.5 m line at 70 to 50 bar, friction by Colebrook.
    let line_flow = |gas: super::gas::Gas| {
        let mut lines = GasNetwork::new(gas);
        let (x, y) = (
            lines.node(GasKind::Supply, 70.0e5),
            lines.node(GasKind::Supply, 50.0e5),
        );
        let p = lines.pipe(x, y, 100_000.0, 0.5, 0.0, None);
        assert!(lines.step(1.0));
        lines.pipes[p].flow
    };
    let invented = line_flow(argonish);
    let methane = FluidPresets::reference()
        .gas("methane_15c")
        .expect("the shipped methane preset");
    let shipped = line_flow(methane);
    assert!(invented > 0.0 && shipped > 0.0, "{invented} vs {shipped}");
    assert!(
        (invented / shipped - 1.0).abs() > 0.01,
        "invented gas flow {invented} should differ from methane's {shipped}"
    );
}

/// Rows are complete and sound, or the file is refused: an unknown field, a
/// missing field, a non-positive value and a repeated id all fail at load, never
/// as a silent default mid-step.
#[test]
fn preset_rows_are_complete_and_sane() {
    // An unknown field is refused (deny_unknown_fields).
    assert!(
        FluidPresets::parse(
            "(liquids: [(id: \"x\", density: 1.0, viscosity: 1.0, temperature: 1.0, bogus: 2.0)], gases: [])"
        )
        .is_err()
    );
    // A missing field is refused.
    assert!(
        FluidPresets::parse("(liquids: [(id: \"x\", density: 1.0, viscosity: 1.0)], gases: [])")
            .is_err()
    );
    // A non-positive stated value is refused.
    assert!(
        FluidPresets::parse(
            "(liquids: [(id: \"x\", density: -1.0, viscosity: 1.0, temperature: 1.0)], gases: [])"
        )
        .is_err()
    );
    assert!(
        FluidPresets::parse(
            "(liquids: [], gases: [(id: \"x\", molar_mass: 0.0, viscosity: 1.0, temperature: 1.0)])"
        )
        .is_err()
    );
    // An id stated twice, even across kinds, is refused.
    assert!(
        FluidPresets::parse(
            "(liquids: [(id: \"x\", density: 1.0, viscosity: 1.0, temperature: 1.0)], \
             gases: [(id: \"x\", molar_mass: 1.0, viscosity: 1.0, temperature: 1.0)])"
        )
        .is_err()
    );
}
