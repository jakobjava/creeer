//! G3.2 step 7 (research 2.8.2/5.4): the hollow-piece crucible
//! link in the step-3 hearth rig. Split from wall_tests.rs for the
//! 400-line limit.

use crate::enclosure::{Crucible, CrucibleSpec};
use crate::fuel_tests::mat;
use crate::heat_state::SolidHeat;
use crate::items::{Form, Piece};
use creeer_math::glam::DVec3;

const AMBIENT: f64 = 293.15;
const PRESSURE: f64 = 101_325.0;

#[test]
fn crucible_inner_reaches_window_after_outer() {
    // Step-3 hearth rig variant (probe-measured, ADR step-7): 100x50 g
    // born-char lumps (5 kg bed — the 20-lump bed quenches under the
    // cold crucible's booked radiation sink, measured) on a Ø0.10 m
    // bed at 300 L/min bellows-class blast, lit at 1273 K (2.2 glowing
    // pockets); with the sink booked the bed peaks at 1156 C — inside
    // the 2.2 bed-core band (1100-1300 C). Jet: 300 L/min through a
    // Ø20 mm nozzle = 15.9 m/s. Cavity radiation contents area = the
    // bed lumps' total surface (100 x 4 pi r^2, r the 50 g equivalent
    // sphere at 160 kg/m3), emissivity the charcoal row's 0.95.
    // Crucible: hollow clay_fired block piece 0.14 x 0.14 x 0.20 m,
    // 20 mm wall (Piece::inside geometry), charge 1 kg
    // copper_c11000 (enthalpy curve only; no melt here).
    use crate::fuel::{FuelLump, equiv_radius};
    use crate::hearth::{Hearth, HearthConfig, HearthLump};
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    let heat = SolidHeat {
        // Lit-bed start at the 2.2 glowing-pocket temperature
        // (1000 C where air reaches); the cold crucible's radiation
        // sink is booked against the bed every step below, so a
        // marginal 950 K start quenches (measured) and is not used.
        surface_k: 1273.15,
        core_k: 1273.15,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, material.density);
    let top = std::f64::consts::PI * 0.05 * 0.05;
    let lumps: Vec<HearthLump> = (0..100)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, &material, radius),
            radiation_area_m2: top / 100.0,
            velocity_scale: 1.0,
            radius_m: radius,
        })
        .collect();
    let cfg = HearthConfig {
        volume_m3: 0.02,
        ambient_k: AMBIENT,
        pressure_pa: PRESSURE,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: top,
        wall_conductance_w_per_k: 1.0,
    };
    let mut hearth = Hearth::new(cfg, lumps, reaction, material.emissivity);
    let piece = Piece {
        material: "clay_fired".to_owned(),
        density: mat("clay_fired").density,
        form: Form::Block {
            size: DVec3::new(0.14, 0.14, 0.20),
        },
        wall: 0.02,
        wear: 0.0,
        edge: None,
        working: None,
    };
    let bed_area = 100.0 * 4.0 * std::f64::consts::PI * radius * radius;
    let mut crucible = Crucible::new(&CrucibleSpec {
        piece,
        material: mat("clay_fired"),
        charge_mass_kg: 1.0,
        charge_material: mat("copper_c11000"),
        cavity_area_m2: bed_area,
        cavity_emissivity: material.emissivity,
        jet_speed_m_s: 0.005 / (std::f64::consts::PI * 0.01 * 0.01),
        pressure_pa: PRESSURE,
        gravity: 9.81,
        initial_k: AMBIENT,
    });
    let q_air = 300.0e-3 / 60.0;
    let (mut outer_t, mut inner_t, mut peak_bed, mut deducted) = (None, None, 0.0f64, 0.0f64);
    let mut outer_at_inner_cross = 0.0f64;
    let stored0 = crucible.stored_joules();
    let dt = 0.1;
    for step in 0..36000usize {
        let t = step as f64 * dt;
        let cav = hearth.bed_temperature_k();
        let gas = hearth.gas.temperature_k;
        peak_bed = peak_bed.max(cav);
        let before = crucible.stored_joules();
        crucible.step(dt, cav, gas);
        let delta = crucible.stored_joules() - before;
        deducted += delta;
        for h in &mut hearth.lumps {
            h.lump.add_sensible_j(-delta / 100.0);
        }
        hearth.step(dt, q_air);
        if outer_t.is_none() && crucible.outer_k() >= 1150.0 + 273.15 {
            outer_t = Some(t);
        }
        if inner_t.is_none() && crucible.inner_k() >= 1050.0 + 273.15 {
            inner_t = Some(t);
            outer_at_inner_cross = crucible.outer_k();
        }
        if outer_t.is_some() && inner_t.is_some() {
            break;
        }
    }
    println!(
        "bed peak {:.0} C; outer 1150 C at {:?} s, inner 1050 C at {:?} s; outer now {:.0} C inner {:.0} C",
        peak_bed - 273.15,
        outer_t,
        inner_t,
        crucible.outer_k() - 273.15,
        crucible.inner_k() - 273.15
    );
    assert!(
        peak_bed >= 1100.0 + 273.15,
        "rig precondition: bed core enters the 2.2 band (peak {peak_bed:.0} K)"
    );
    assert!(
        outer_t.is_some(),
        "outer node reaches 1150 C in the run (now {:.0} C)",
        crucible.outer_k() - 273.15
    );
    assert!(
        inner_t.is_some(),
        "inner node reaches 1050 C while outer is past 1150 C (inner now {:.0} C)",
        crucible.inner_k() - 273.15
    );
    assert!(
        outer_at_inner_cross > 1050.0 + 273.15,
        "the charge lags its wall: when the inner node crossed 1050 C the outer was hotter ({:.0} C)",
        outer_at_inner_cross - 273.15
    );
    let imbalance = crucible
        .network()
        .ledger()
        .relative_imbalance(crucible.stored_joules());
    assert!(
        imbalance.abs() < 1e-9,
        "crucible link ledger closes: {imbalance:e}"
    );
    let stored_delta = crucible.stored_joules() - stored0;
    assert!(
        (deducted - stored_delta).abs() <= 1e-6 * stored_delta.abs().max(1.0),
        "bed deductions {deducted:.1} J = crucible stored gain {stored_delta:.1} J"
    );
}
