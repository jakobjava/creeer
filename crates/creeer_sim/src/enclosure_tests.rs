//! G3.2 step 4 (research section 8 step 4, bands 2.3/2.8.3): coverage
//! sweep on a virgin charge (char yield, brands, burn-to-ash monotone
//! in leak area) and a sealed charge at its sealing-time state
//! (part-carbonised, core 450-550 C while the remaining virgin cooks,
//! then 12 h cooling without reheat). Rig (all stated): an 18-lump
//! spruce pile (3x3 base + 3x3 top, 1 kg dry lumps touching at radius
//! 0.0828 m = the equivalent sphere at the row density 420 kg/m3),
//! earth cover = one shell piece banked up the pile sides (sphere
//! centre 0.55 m below the pile centre; its radius is the calibrated
//! geometry knob for the uncovered share, binary-searched against the
//! registry's own sample measurement — top patches open first),
//! cover data from the clay_unfired row (k = 0.6 W/(m K)) over 0.15 m
//! (research 2.4 earth cover 10-20 cm), two base inlet vents (r
//! 0.015 m at the front base) and one top outlet (r 0.045 m), Cd 0.6
//! (sharp hole, B.4). Start temperatures are stated lit states
//! (kindling not modelled).

use crate::enclosure::{
    CoverPiece, EnclosureRegistry, EnclosureSpec, StackLump, VentOpening, measure_coverage,
};
use crate::fuel::{FuelLump, equiv_radius};
use crate::fuel_tests::mat;
use crate::hearth_tests::steps_for;
use crate::heat_state::SolidHeat;
use creeer_materials::elements::atomic_weight;
use creeer_math::glam::DVec3;

pub(crate) const AMBIENT: f64 = 293.15;
pub(crate) const LUMP_KG: f64 = 1.0;
pub(crate) const N_LUMPS: usize = 18;

pub(crate) fn lump_radius() -> f64 {
    equiv_radius(LUMP_KG, 420.0)
}

fn pile_centres() -> Vec<DVec3> {
    let r = lump_radius();
    let mut v = Vec::new();
    for layer in 0..2 {
        for ix in -1..=1 {
            for iz in -1..=1 {
                v.push(DVec3::new(
                    ix as f64 * 2.0 * r,
                    r + layer as f64 * 2.0 * r,
                    iz as f64 * 2.0 * r,
                ));
            }
        }
    }
    v
}

fn pile_lumps(temp_k: f64, charred: f64, moisture: f64) -> Vec<StackLump> {
    let material = mat("spruce_c24");
    let heat = SolidHeat {
        surface_k: temp_k,
        core_k: temp_k,
        moisture_dry: moisture,
        charred,
    };
    let r = lump_radius();
    pile_centres()
        .into_iter()
        .enumerate()
        .map(|(i, centre)| StackLump {
            centre,
            // 1 kg dry matter per lump (water rides on top of it).
            lump: FuelLump::new(LUMP_KG * (1.0 + moisture), &heat, &material, r),
            radius_m: r,
            // Bottom layer (first 9) rests on the ground plate.
            on_nonfuel_support: i < 9,
        })
        .collect()
}

/// Shell radius giving (nearest) the target uncovered share, by the
/// registry's own sample measurement (monotone in radius). The shell
/// sphere sits 0.55 m below the pile centre, banked up the sides:
/// shrinking it opens the top first.
fn shell_for_uncovered(target: f64) -> CoverPiece {
    let centres = pile_centres();
    let radii = vec![lump_radius(); centres.len()];
    let centre = DVec3::new(0.0, -0.55, 0.0);
    let frac = |radius: f64| {
        measure_coverage(
            &centres,
            &radii,
            &[CoverPiece {
                centre,
                radius_m: radius,
            }],
        )
        .0
        .uncovered_fraction
    };
    if target <= 0.0 {
        return CoverPiece {
            centre,
            radius_m: 1.2,
        };
    }
    let (mut lo, mut hi) = (0.3f64, 1.2f64);
    let mut best = (f64::INFINITY, 0.6);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        let f = frac(mid);
        if (f - target).abs() < best.0 {
            best = ((f - target).abs(), mid);
        }
        if f > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    CoverPiece {
        centre,
        radius_m: best.1,
    }
}

pub(crate) fn pile_spec(
    uncovered_target: f64,
    temp_k: f64,
    sealed: bool,
    charred: f64,
    moisture: f64,
) -> EnclosureSpec {
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let (inlet_vents, outlet_vents) = if sealed {
        (Vec::new(), Vec::new())
    } else {
        (
            vec![
                VentOpening {
                    centre: DVec3::new(-0.15, 0.03, 0.22),
                    radius_m: 0.015,
                    discharge_coeff: 0.6,
                },
                VentOpening {
                    centre: DVec3::new(0.15, 0.03, 0.22),
                    radius_m: 0.015,
                    discharge_coeff: 0.6,
                },
            ],
            vec![VentOpening {
                centre: DVec3::new(0.0, 0.42, 0.0),
                radius_m: 0.045,
                discharge_coeff: 0.6,
            }],
        )
    };
    EnclosureSpec {
        lumps: pile_lumps(temp_k, charred, moisture),
        cover: vec![shell_for_uncovered(uncovered_target)],
        inlet_vents,
        outlet_vents,
        cover_thickness_m: 0.15,
        cover_conductivity_w_per_m_k: 0.6,
        ambient_k: AMBIENT,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        reaction,
        emissivity: material.emissivity,
    }
}

pub(crate) fn totals(reg: &EnclosureRegistry) -> (f64, f64, f64) {
    let h = &reg.enclosures()[0].hearth();
    (
        h.lumps.iter().map(|x| x.lump.char_kg()).sum(),
        h.lumps.iter().map(|x| x.lump.virgin_kg()).sum(),
        h.lumps.iter().map(|x| x.lump.ash_kg()).sum(),
    )
}

struct Outcome {
    char_kg: f64,
    virgin_kg: f64,
    ash_kg: f64,
    burned_kg: f64,
    peak_bed_c: f64,
    final_bed_c: f64,
    uncovered: f64,
    carbon_worst_rel: f64,
    energy_rel: f64,
}

fn run_arm(uncovered: f64, temp_k: f64, duration_s: f64) -> Outcome {
    // Virgin oven-dry charge: the sweep isolates coverage/airflow
    // (the sealed test below states its own air-dry charge).
    let spec = pile_spec(uncovered, temp_k, uncovered <= 0.0, 0.0, 0.0);
    let centres: Vec<DVec3> = spec.lumps.iter().map(|l| l.centre).collect();
    let radii: Vec<f64> = spec.lumps.iter().map(|l| l.radius_m).collect();
    let (cov, _) = measure_coverage(&centres, &radii, &spec.cover);
    let mut reg = EnclosureRegistry::default();
    assert_eq!(reg.rebuild(spec), 1, "one pile, one enclosure");
    let dt = 1.0;
    let steps = steps_for(duration_s, dt);
    let m_c = atomic_weight(6) * 1e-3;
    let initial_c = {
        let h = reg.enclosures()[0].hearth();
        h.solid_carbon_mol() + h.gas.carbon_moles(&h.sys)
    };
    let (h_solid0, h_gas0) = {
        let h = reg.enclosures()[0].hearth();
        (h.solid_sensible_j(), h.gas_enthalpy_j())
    };
    let (mut burned, mut peak, mut exhaust_c, mut worst_c) = (0.0, 0.0f64, 0.0, 0.0f64);
    let (mut air_e, mut exh_e, mut rad_e, mut wall_e, mut corr_e) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for _ in 0..steps {
        let out = reg.step(dt);
        // Burned to gas: direct oxidation plus Boudouard gasification
        // (step 3b's channel; on the leaky arms at these temperatures
        // the gasification share dominates — see ADR-0065 step-3b).
        burned += (out[0].hearth.oxidised_carbon_mol + out[0].hearth.gasified_carbon_mol) * m_c;
        peak = peak.max(out[0].hearth.bed_temperature_k);
        exhaust_c += out[0].hearth.exhaust_carbon_mol;
        air_e += out[0].hearth.air_enthalpy_j;
        exh_e += out[0].hearth.exhaust_enthalpy_j;
        rad_e += out[0].hearth.radiation_j;
        wall_e += out[0].hearth.wall_loss_j;
        corr_e += out[0].hearth.transfer_correction_j;
        let h = reg.enclosures()[0].hearth();
        let acc = h.solid_carbon_mol() + h.gas.carbon_moles(&h.sys) + exhaust_c;
        worst_c = worst_c.max((acc - initial_c).abs() / initial_c);
    }
    let energy_rel = {
        let h = reg.enclosures()[0].hearth();
        let actual = (h.solid_sensible_j() - h_solid0) + (h.gas_enthalpy_j() - h_gas0);
        let booked = air_e - exh_e - rad_e - wall_e + corr_e;
        let scale = air_e.abs() + exh_e.abs() + rad_e.abs() + wall_e.abs() + corr_e.abs();
        (actual - booked).abs() / scale.max(1.0)
    };
    let (char_kg, virgin_kg, ash_kg) = totals(&reg);
    Outcome {
        char_kg,
        virgin_kg,
        ash_kg,
        burned_kg: burned,
        peak_bed_c: peak - 273.15,
        final_bed_c: reg.enclosures()[0].hearth().bed_temperature_k() - 273.15,
        uncovered: cov.uncovered_fraction,
        carbon_worst_rel: worst_c,
        energy_rel,
    }
}

#[test]
fn covering_sweep_char_yield_brands_and_ash_move_monotone() {
    // Lit charge at 425 C (kindling state, stated), 6 h at 1 s: the
    // sealed arm's self-heat must carry its pyrolysis (FAO front)
    // while leak arms trade heat for air through the same ports.
    let start_k = 425.0 + 273.15;
    let duration = 6.0 * 3600.0;
    let arms: Vec<Outcome> = [0.0, 0.10, 0.40]
        .iter()
        .map(|&u| run_arm(u, start_k, duration))
        .collect();
    let dry0 = N_LUMPS as f64 * LUMP_KG;
    for a in &arms {
        println!(
            "uncovered {:.3}: char yield {:.3} kg ({:.1} %), brands(virgin) {:.3} kg ({:.1} %), \
             ash {:.3} kg, burned {:.3} kg, peak bed {:.0} C, final {:.0} C",
            a.uncovered,
            a.char_kg,
            100.0 * a.char_kg / dry0,
            a.virgin_kg,
            100.0 * a.virgin_kg / dry0,
            a.ash_kg,
            a.burned_kg,
            a.peak_bed_c,
            a.final_bed_c
        );
    }
    let (sealed, mid, leaky) = (&arms[0], &arms[1], &arms[2]);
    assert!(
        sealed.char_kg >= mid.char_kg && mid.char_kg >= leaky.char_kg,
        "char yield must not increase with leak: {:.3} / {:.3} / {:.3}",
        sealed.char_kg,
        mid.char_kg,
        leaky.char_kg
    );
    assert!(
        sealed.virgin_kg <= mid.virgin_kg + 1e-9 && mid.virgin_kg <= leaky.virgin_kg,
        "brand fraction must not decrease with leak: {:.3} / {:.3} / {:.3}",
        sealed.virgin_kg,
        mid.virgin_kg,
        leaky.virgin_kg
    );
    assert!(
        leaky.burned_kg >= 1.25 * sealed.burned_kg && leaky.burned_kg > 0.005 * dry0,
        "40 % case burns >=25 % more to ash than sealed (and >0.5 % of charge): {:.3} vs {:.3} kg",
        leaky.burned_kg,
        sealed.burned_kg
    );
    // Ledgers on the sealed virgin arm (the enclosure-scale mass and
    // energy closure of brief step 4; leaky arms run to >700 C spikes
    // where the parcel solver tolerance is recorded in the ADR).
    assert!(
        sealed.carbon_worst_rel <= 1e-9,
        "sealed-arm carbon ledger worst rel {:.1e}",
        sealed.carbon_worst_rel
    );
    assert!(
        sealed.energy_rel <= 1e-6,
        "sealed-arm energy ledger rel {:.1e}",
        sealed.energy_rel
    );
}
