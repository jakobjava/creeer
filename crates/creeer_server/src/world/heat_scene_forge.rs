//! The forge segment of the G3.2 fire play scene (step 8): one
//! hand-pumped chamber feeding a hot site through the booked mean
//! nozzle flow, three more sites live at stated flow. Split from
//! `heat_scene.rs` for the 400-line limit; rigs and sources there.

use super::rig::{CH_CLOSED, chamber_geom, hand_drive, hand_target};
use super::{AMBIENT_K, AMBIENT_PA, FORGE_S, ForgeOutcome, SITE_DT_S, SITES, STEADY_L_MIN, TICK_S};
use crate::world::hot_site::HotSite;
use creeer_materials::MaterialTable;
use creeer_materials::species::R;
use creeer_sim::chamber::Chamber;
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::hearth::{Hearth, HearthConfig, HearthLump};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::Bulk;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;
use std::f64::consts::PI;
use std::time::Instant;

// --- The forge site (S2 rig restated; hot_site_tests.rs values) ---
/// The step-3 bed: 20 born-char lumps of 50 g at the 950 K lit start,
/// the O0.15 m top, wall 1.0 W/K, gas 0.02 m3.
const BED_K0: f64 = 950.0;
const TOP_M2: f64 = PI * 0.075 * 0.075;
/// Crucible exchange area (m2): a stated 6 cm cube, all but its top.
const EXCHANGE_M2: f64 = 5.0 * 0.06 * 0.06;
const CHARGE_KG: f64 = 0.3;

/// One S2-rig hot site (charcoal bed, bronze charge in a fired-clay
/// cube crucible) at the stated `airflow_l_min`.
fn forge_site(d: &Densities, airflow_l_min: f64) -> HotSite {
    let charcoal = d.material("charcoal_wood").expect("charcoal row");
    let reaction = charcoal.reaction.clone().expect("bed reacts");
    let heat = SolidHeat {
        surface_k: BED_K0,
        core_k: BED_K0,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, charcoal.density);
    let lumps: Vec<HearthLump> = (0..20)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, charcoal, radius),
            radius_m: radius,
            radiation_area_m2: TOP_M2 / 20.0,
            velocity_scale: 1.0,
        })
        .collect();
    let cfg = HearthConfig {
        volume_m3: 0.02,
        ambient_k: AMBIENT_K,
        pressure_pa: AMBIENT_PA,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: TOP_M2,
        wall_conductance_w_per_k: 1.0,
    };
    let hearth = Hearth::new(cfg, lumps, reaction, charcoal.emissivity);
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let clay = d.material("fired_clay").expect("clay row");
    HotSite::new(
        hearth,
        LiquidPool::from_bulk(Bulk::of(bronze, CHARGE_KG, AMBIENT_K)),
        EXCHANGE_M2,
        clay.emissivity,
        airflow_l_min * 1e-3 / 60.0,
    )
}

/// The forge segment: site 0 pumped by the scripted hand (mean
/// nozzle flow booked each 0.1 s window into the site's stated
/// airflow seam), the other sites live at the stated steady flow.
/// Returns the outcomes and every master tick's wall time (ms).
pub(super) fn run_forge(d: &Densities, table: &MaterialTable) -> (ForgeOutcome, Vec<f64>) {
    let mut tick_ms: Vec<f64> = Vec::new();
    let mut sites: Vec<HotSite> = (0..SITES)
        .map(|k| {
            if k == 0 {
                forge_site(d, 0.0)
            } else {
                forge_site(d, STEADY_L_MIN)
            }
        })
        .collect();
    let mut chamber = Chamber::new(chamber_geom(d), CH_CLOSED, AMBIENT_PA);
    let mol_per_m3 = AMBIENT_PA / (R * AMBIENT_K);
    #[allow(clippy::cast_possible_truncation)] // exact multiple (600 s at 1/60 s)
    let total_ticks = (FORGE_S / TICK_S).round() as usize;
    let mut window_mol = 0.0f64;
    let mut window_n = 0usize;
    let mut peak_bed = f64::MIN;
    let mut peak_any = f64::MIN;
    let mut min_fraction = 1.0f64;
    let mut pool_at_min_kg = CHARGE_KG;
    for i in 0..total_ticks {
        let t0 = Instant::now();
        #[allow(clippy::cast_precision_loss)] // tick count
        let t = i as f64 * TICK_S;
        let (target, vel) = hand_target(t);
        let before = chamber.nozzle_out_mol;
        chamber.step(TICK_S, &hand_drive(target, vel));
        window_mol += chamber.nozzle_out_mol - before;
        window_n += 1;
        if window_n == 6 {
            let q_mean = (window_mol / mol_per_m3 / SITE_DT_S).max(0.0);
            sites[0].set_airflow_m3_s(q_mean);
            for (k, site) in sites.iter_mut().enumerate() {
                let out = site.step(SITE_DT_S, table);
                peak_any = peak_any.max(out.bed_temperature_k);
                if k == 0 {
                    peak_bed = peak_bed.max(out.bed_temperature_k);
                    let fraction = site.charge_bulk().phase_fraction_solid;
                    if fraction < min_fraction {
                        min_fraction = fraction;
                        pool_at_min_kg = site.charge_bulk().mass;
                    }
                }
            }
            window_mol = 0.0;
            window_n = 0;
        }
        tick_ms.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    let mean_l_min = chamber.nozzle_out_mol / mol_per_m3 * 1e3 / FORGE_S * 60.0;
    (
        ForgeOutcome {
            peak_bed_c: peak_bed - 273.15,
            final_bed_c: sites[0].bed_temperature_k() - 273.15,
            final_charge_k: sites[0].charge_bulk().temperature,
            min_fraction_solid: min_fraction,
            final_fraction_solid: sites[0].charge_bulk().phase_fraction_solid,
            pool_mass_at_min_kg: pool_at_min_kg,
            final_pool_mass_kg: sites[0].charge_bulk().mass,
            mean_l_min,
            peak_bed_any_c: peak_any - 273.15,
        },
        tick_ms,
    )
}
