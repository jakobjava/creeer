//! G3.2 step-7 fix round (REVIEW.md blocker 1 + minor 4): the
//! generic hollow-piece link built from MEASURED areas/thickness
//! of a hollow Rod piece (no form matched in the constructor),
//! driven in the step-3 hearth rig variant. Crossings are asserted
//! inside stated windows (5-45 min: the 2.8.2 furnace window at
//! rig scale; the block-geometry rig measured inner 690 s /
//! outer 753 s), with the ordering the physics gives: at the
//! inner crossing the outer is hotter (lag), and by the outer
//! 1150 degC crossing the inner has already passed 1050 degC.

use crate::enclosure::{HollowLink, HollowLinkSpec};
use crate::fuel_tests::mat;
use crate::heat_state::SolidHeat;

const AMBIENT: f64 = 293.15;
const PRESSURE: f64 = 101_325.0;

#[test]
fn hollow_link_from_rod_measurements_reaches_window() {
    // Measured inputs from a hollow Rod piece (radius 0.08 m,
    // length 0.24 m, wall 0.015 m — the low end of the 2.7 hollow
    // wall range 15-25 mm; clay_fired density 1900): outer surface
    // incl. both ends, inner surface of the bore (r 0.065 m, length
    // 0.21 m), shell mass from the shell volume. (A 25 mm wall was
    // measured first: its heavier sink quenches this bed — probe
    // recorded in the ADR fix-round note.) The constructor
    // receives only these numbers.
    let (rod_r, rod_len, wall) = (0.08f64, 0.24f64, 0.015f64);
    let inner_r = rod_r - wall;
    let inner_len = rod_len - 2.0 * wall;
    let outer_area =
        2.0 * std::f64::consts::PI * rod_r * rod_len + 2.0 * std::f64::consts::PI * rod_r * rod_r;
    let inner_area = 2.0 * std::f64::consts::PI * inner_r * inner_len
        + 2.0 * std::f64::consts::PI * inner_r * inner_r;
    let clay = mat("clay_fired");
    let shell_vol = std::f64::consts::PI * (rod_r * rod_r - inner_r * inner_r) * inner_len
        + 2.0 * std::f64::consts::PI * rod_r * rod_r * wall;
    let wall_mass = shell_vol * clay.density;
    assert!(
        wall_mass > 0.0 && outer_area > inner_area,
        "rod measurements sane"
    );

    // Step-3 hearth rig variant (as in the pre-fix block rig):
    // 100x50 g born-char lumps on a Ø0.10 m bed at 300 L/min,
    // lit at 1273 K; with the link sink booked the bed peaks in
    // the 2.2 band (1100-1300 C). Jet 15.9 m/s (300 L/min through
    // a Ø20 mm nozzle). Contents area = bed lumps' total surface.
    use crate::fuel::{FuelLump, equiv_radius};
    use crate::hearth::{Hearth, HearthConfig, HearthLump};
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    let heat = SolidHeat {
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
    let bed_area = 100.0 * 4.0 * std::f64::consts::PI * radius * radius;
    let mut link = HollowLink::new(&HollowLinkSpec {
        outer_area_m2: outer_area,
        inner_area_m2: inner_area,
        wall_thickness_m: wall,
        wall_mass_kg: wall_mass,
        material: clay,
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
    let (mut outer_at_inner, mut inner_at_outer) = (0.0f64, 0.0f64);
    let stored0 = link.stored_joules();
    let dt = 0.1;
    for step in 0..36000usize {
        let t = step as f64 * dt;
        let cav = hearth.bed_temperature_k();
        let gas = hearth.gas.temperature_k;
        peak_bed = peak_bed.max(cav);
        let before = link.stored_joules();
        link.step(dt, cav, gas);
        let delta = link.stored_joules() - before;
        deducted += delta;
        for h in &mut hearth.lumps {
            h.lump.add_sensible_j(-delta / 100.0);
        }
        hearth.step(dt, q_air);
        if outer_t.is_none() && link.outer_k() >= 1150.0 + 273.15 {
            outer_t = Some(t);
            inner_at_outer = link.inner_k();
        }
        if inner_t.is_none() && link.inner_k() >= 1050.0 + 273.15 {
            inner_t = Some(t);
            outer_at_inner = link.outer_k();
        }
        if outer_t.is_some() && inner_t.is_some() {
            break;
        }
    }
    println!(
        "bed peak {:.0} C; inner 1050 C at {:?} s (outer then {:.0} C), outer 1150 C at {:?} s (inner then {:.0} C)",
        peak_bed - 273.15,
        inner_t,
        outer_at_inner - 273.15,
        outer_t,
        inner_at_outer - 273.15
    );
    assert!(
        peak_bed >= 1100.0 + 273.15,
        "rig precondition: bed core enters the 2.2 band (peak {peak_bed:.0} K)"
    );
    let (ot, it) = (
        outer_t.expect("outer node reaches 1150 C in the run"),
        inner_t.expect("inner node reaches 1050 C in the run"),
    );
    assert!(
        (300.0..=2700.0).contains(&ot),
        "outer crossing inside the stated window: {ot} s"
    );
    assert!(
        (300.0..=2700.0).contains(&it),
        "inner crossing inside the stated window: {it} s"
    );
    assert!(
        outer_at_inner > 1050.0 + 273.15,
        "at the inner crossing the outer is hotter (lag): {:.0} C",
        outer_at_inner - 273.15
    );
    assert!(
        inner_at_outer >= 1050.0 + 273.15,
        "by the outer 1150 C crossing the inner has passed 1050 C: {:.0} C",
        inner_at_outer - 273.15
    );
    let imbalance = link
        .network()
        .ledger()
        .relative_imbalance(link.stored_joules());
    assert!(
        imbalance.abs() <= 1e-6,
        "hollow link ledger closes: {imbalance:e}"
    );
    let stored_delta = link.stored_joules() - stored0;
    assert!(
        (deducted - stored_delta).abs() <= 1e-6 * stored_delta.abs().max(1.0),
        "bed deductions {deducted:.1} J = link stored gain {stored_delta:.1} J"
    );
}
