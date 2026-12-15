//! G3.2 step 3 (research section 8 step 3, bands from section 2.6): a fixed
//! charcoal bed at swept airflow smoulders below 700 degC at zero flow,
//! peaks 1050-1350 degC near 200-400 L/min, and falls at least 80 K by
//! 900 L/min. The rig is fully stated: born-char `charcoal_wood` lumps by the
//! step-2 construction (50 g, `charred = 1`, equivalent-sphere radius), a
//! Ø0.15 m forge hearth (research 2.2 scale), bed cross-section and exposed
//! radiating surface both that Ø0.15 m top, wall conductance 1.0 W/K
//! (clay k 0.8 W/(m K) x A 0.25 m2 / L 0.20 m, research 2.4/B.3), gas volume
//! 0.02 m3 (cavity plus hood/flue base), ambient 293.15 K
//! and 101325 Pa, air O2 mole fraction 0.21 (rest N2, Ar lumped, 5.3).
//! Airflow is stated volumetrically at ambient; the orifice port law that
//! step 4 will drive it through is tested against Appendix B.4 below.

use crate::fuel::{FuelLump, equiv_radius};
use crate::fuel_tests::mat;
use crate::hearth::{Hearth, HearthConfig, HearthLump, Port, orifice_flow_m3_s};
use crate::heat_state::SolidHeat;
use std::time::Instant;

pub(crate) const AMBIENT_K: f64 = 293.15;
pub(crate) const LUMP_MASS_KG: f64 = 0.05;
pub(crate) const N_LUMPS: usize = 20;
/// Ignited-bed start temperature (K): the kindling phase is not modelled,
/// the rig starts from a lit bed (research 2.2 glowing pockets ~1000 °C
/// where air reaches; the row's ignition surface is 450 °C). 950 K sits
/// below the zero-flow 700 °C bound, so the zero-flow arm must earn its
/// smoulder by cooling, never by starting hot.
pub(crate) const BED_T0_K: f64 = 950.0;
pub(crate) const DURATION_S: f64 = 600.0;
pub(crate) const DT: f64 = 0.1;

pub(crate) fn rig_config() -> HearthConfig {
    let top = std::f64::consts::PI * 0.075 * 0.075;
    HearthConfig {
        volume_m3: 0.02,
        ambient_k: AMBIENT_K,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: top,
        wall_conductance_w_per_k: 1.0,
    }
}

pub(crate) fn build_hearth(n_lumps: usize) -> Hearth {
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    let heat = SolidHeat {
        surface_k: BED_T0_K,
        core_k: BED_T0_K,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(LUMP_MASS_KG, material.density);
    // The rig's exposed top (Ø0.15 m) is shared equally per lump; the
    // uniform bed sees the superficial velocity everywhere (scale 1).
    let top = std::f64::consts::PI * 0.075 * 0.075;
    let lumps: Vec<HearthLump> = (0..n_lumps)
        .map(|_| HearthLump {
            lump: FuelLump::new(LUMP_MASS_KG, &heat, &material, radius),
            radiation_area_m2: top / n_lumps as f64,
            velocity_scale: 1.0,
            radius_m: radius,
        })
        .collect();
    Hearth::new(rig_config(), lumps, reaction, material.emissivity)
}

pub(crate) fn flow_m3_s(litres_per_min: f64) -> f64 {
    litres_per_min * 1e-3 / 60.0
}

/// Whole steps in `duration_s` at `dt`: the rigs pass exact multiples
/// (600 s at 0.05/0.1/0.2 s), so the rounded quotient is the exact count.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn steps_for(duration_s: f64, dt: f64) -> usize {
    (duration_s / dt).round() as usize
}

pub(crate) struct Arm {
    pub peak_bed_k: f64,
    pub peak_gas_k: f64,
    pub final_bed_k: f64,
    pub char_left_kg: f64,
    pub us_per_step: f64,
    /// Lowest gas O2 mole fraction reached during the arm.
    pub min_o2_fraction: f64,
}

/// Runs one sweep arm, recording peak bed/gas temperatures and the mean
/// wall-clock cost per step (printed by the sweep test; no timing assert —
/// the spike numbers live in ADR-0065).
pub(crate) fn run_arm(flow_l_min: f64, dt: f64, duration_s: f64, n_lumps: usize) -> (Arm, Hearth) {
    let mut hearth = build_hearth(n_lumps);
    let steps = steps_for(duration_s, dt);
    let q = flow_m3_s(flow_l_min);
    let mut peak_bed = hearth.bed_temperature_k();
    let mut peak_gas = hearth.gas.temperature_k;
    let i_o2 = hearth.sys.index("O2").expect("o2");
    let mut min_o2 = hearth.gas.mole_fraction(&hearth.sys, i_o2);
    let start = Instant::now();
    for _ in 0..steps {
        let out = hearth.step(dt, q);
        peak_bed = peak_bed.max(out.bed_temperature_k);
        peak_gas = peak_gas.max(out.gas_temperature_k);
        min_o2 = min_o2.min(hearth.gas.mole_fraction(&hearth.sys, i_o2));
    }
    let elapsed = start.elapsed().as_secs_f64();
    let arm = Arm {
        peak_bed_k: peak_bed,
        peak_gas_k: peak_gas,
        final_bed_k: hearth.bed_temperature_k(),
        char_left_kg: hearth.lumps.iter().map(|h| h.lump.char_kg()).sum(),
        us_per_step: if steps > 0 {
            elapsed * 1e6 / steps as f64
        } else {
            0.0
        },
        min_o2_fraction: min_o2,
    };
    (arm, hearth)
}

#[test]
fn airflow_sweep_matches_the_research_curve_shape() {
    // Binding bands, research 2.6/section 8 step 3: below 700 C at zero
    // flow; peak 1050-1350 C near 200-400 L/min; at least 80 K below the
    // peak by 900 L/min. Flows sampled 0/100/300/600/900: the sampled
    // representative of the 200-400 window is 300 L/min.
    let flows = [0.0, 100.0, 300.0, 600.0, 900.0];
    let mut peaks_c: Vec<f64> = Vec::new();
    for &flow in &flows {
        let (arm, _) = run_arm(flow, DT, DURATION_S, N_LUMPS);
        peaks_c.push(arm.peak_bed_k - 273.15);
        println!(
            "flow {flow:4.0} L/min: peak bed {:.0} C, peak gas {:.0} C, \
             final bed {:.0} C, char left {:.3} kg, {:.1} us/step",
            arm.peak_bed_k - 273.15,
            arm.peak_gas_k - 273.15,
            arm.final_bed_k - 273.15,
            arm.char_left_kg,
            arm.us_per_step
        );
    }
    assert!(
        peaks_c[0] < 700.0,
        "zero flow smoulders below 700 C (measured {:.0} C)",
        peaks_c[0]
    );
    let (peak_flow, peak_c) = flows
        .iter()
        .zip(&peaks_c)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .expect("flows");
    assert!(
        (1050.0..=1350.0).contains(peak_c),
        "peak bed {peak_c:.0} C in the 1050-1350 C band"
    );
    assert!(
        (*peak_flow - 300.0).abs() < 1e-9,
        "peak occurs at 300 L/min (measured argmax {peak_flow:.0} L/min)"
    );
    assert!(
        peaks_c[4] <= peak_c - 80.0,
        "900 L/min falls >=80 K from the peak ({:.0} C vs {peak_c:.0} C)",
        peaks_c[4]
    );
}

#[test]
fn orifice_law_matches_the_appendix_b4_nozzle() {
    // B.4: Cd 0.62, A 3.14e-4 m2 (Ø20 mm nozzle), dp 1 kPa, rho 1.2 ->
    // Q ~ 7.9e-3 m3/s = 475 L/min. Sign follows dp (research 5.5).
    let port = Port {
        area_m2: 3.14e-4,
        discharge_coeff: 0.62,
    };
    let q = orifice_flow_m3_s(&port, 1000.0, 1.2);
    let rel = (q - 475.0e-3 / 60.0).abs() / (475.0e-3 / 60.0);
    assert!(rel <= 0.02, "nozzle flow {q:.5} m3/s, rel diff {rel:.3}");
    assert!((orifice_flow_m3_s(&port, -1000.0, 1.2) + q).abs() < 1e-15);
    assert_eq!(orifice_flow_m3_s(&port, 0.0, 1.2), 0.0);
}

#[test]
fn virgin_bed_burnout_ash_ledger_closes() {
    // Blocker 1 (S4 fix round 1): spent-lump retirement must not
    // silently drop ash mass. Virgin (unpyrolysed at build) fuel
    // lumps in the stratified hearth (T1 rig shape, 300 L/min):
    // they pyrolyse in-hearth (ash produced in-lump by the row's
    // ash fraction), their char burns away and the spent lumps
    // retire — their ash must land in the hearth ash sink,
    // booked, and total solid mass must close: mass in = lumps
    // left + ash sink + booked gas losses (steam, oxidised/
    // gasified carbon, volatile elements) to 1e-9 kg at every
    // sampled step. The born-char T1 rig (ash = 0) cannot see
    // this loss; virgin fuel can. Ash identity: sink + ash still
    // in lumps = pyrolysed dry mass x the row ash fraction.
    // Row choice stated: spruce-row virgin beds freeze with char
    // remaining in this parcel model (ash-layer diffusivity
    // 2e-6 m2/s makes oxidation layer-bound past any horizon —
    // measured: 0.1 kg and 2 g spruce lumps both stall), so the
    // virgin lumps use the charcoal row, whose char the model
    // burns to burnout (the T1 rig's fuel). The ash path under
    // test (pyrolysis ash -> retirement sink) is row-generic.
    let material = mat("charcoal_wood");
    let reaction = material.reaction.clone().expect("charcoal reacts");
    let ash_frac = reaction.elements.ash;
    let heat = SolidHeat {
        surface_k: 950.0,
        core_k: 950.0,
        moisture_dry: 0.0,
        charred: 0.0,
    };
    let radius = equiv_radius(0.05, material.density);
    let top = std::f64::consts::PI * 0.075 * 0.075;
    let lumps: Vec<HearthLump> = (0..80)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, &material, radius),
            radius_m: radius,
            radiation_area_m2: top / 80.0,
            velocity_scale: 1.0,
        })
        .collect();
    let mut h = Hearth::new(rig_config(), lumps, reaction, material.emissivity).with_layer_count(4);
    let mass_in: f64 = h.lumps.iter().map(|x| x.lump.mass_kg()).sum();
    let m_c = creeer_materials::elements::atomic_weight(6) * 1e-3;
    let i_h2o = h.sys.index("H2O").expect("steam species");
    let m_h2o = h.sys.species[i_h2o].molar_mass;
    let q = flow_m3_s(300.0);
    let (mut steam_kg, mut carbon_kg, mut volatiles_kg) = (0.0f64, 0.0f64, 0.0f64);
    let mut steps = 0usize;
    let mut worst_residual = 0.0f64;
    while steps < 200_000 {
        let out = h.step(DT, q);
        steam_kg += out.steam_mol * m_h2o;
        carbon_kg += (out.oxidised_carbon_mol + out.gasified_carbon_mol) * m_c;
        volatiles_kg += out.volatile_elements_kg;
        steps += 1;
        if steps.is_multiple_of(600) {
            let solid_left: f64 = h.lumps.iter().map(|x| x.lump.mass_kg()).sum();
            let residual =
                (mass_in - solid_left - h.ash_kg - steam_kg - carbon_kg - volatiles_kg).abs();
            worst_residual = worst_residual.max(residual);
        }
        if h.ash_kg > 0.0 {
            break;
        }
    }
    let solid_left: f64 = h.lumps.iter().map(|x| x.lump.mass_kg()).sum();
    let residual = (mass_in - solid_left - h.ash_kg - steam_kg - carbon_kg - volatiles_kg).abs();
    worst_residual = worst_residual.max(residual);
    let ash_in_lumps: f64 = h.lumps.iter().map(|x| x.lump.ash_kg()).sum();
    let virgin_left: f64 = h.lumps.iter().map(|x| x.lump.virgin_kg()).sum();
    let pyrolysed_dry = mass_in - virgin_left;
    let ash_expected_total = pyrolysed_dry * ash_frac;
    println!(
        "virgin burnout: {steps} steps, lumps left {}, mass in {mass_in:.6} kg,          ash sink {:.9} kg, ash in lumps {:.9} kg (pyrolysed-ash total {:.9} kg),          steam {steam_kg:.6} kg, carbon {carbon_kg:.6} kg, volatiles {volatiles_kg:.6} kg,          worst mass residual {worst_residual:.3e} kg",
        h.lumps.len(),
        h.ash_kg,
        ash_in_lumps,
        ash_expected_total
    );
    assert!(
        h.ash_kg > 0.0,
        "spent virgin lumps retired with ash into the sink ({:.9} kg)",
        h.ash_kg
    );
    assert!(
        worst_residual <= 1e-9,
        "solid mass ledger residual {worst_residual:.3e} kg within 1e-9          (ash sink {:.9} kg of {mass_in:.6} kg in)",
        h.ash_kg
    );
    assert!(
        (h.ash_kg + ash_in_lumps - ash_expected_total).abs() <= 1e-9,
        "ash identity: sink + in-lump ash {:.9} kg equals pyrolysed ash          {:.9} kg (row fraction {ash_frac})",
        h.ash_kg + ash_in_lumps,
        ash_expected_total
    );
}
