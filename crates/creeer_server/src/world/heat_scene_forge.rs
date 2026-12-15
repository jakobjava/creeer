//! The forge segment of the G3.2 fire play scene (step 8): one
//! hand-pumped chamber feeding a hot site through the booked mean
//! nozzle flow, three more sites live at stated flow. Split from
//! `heat_scene.rs` for the 400-line limit; rigs and sources there.

use super::{AMBIENT_K, AMBIENT_PA, FORGE_S, ForgeOutcome, SITE_DT_S, SITES, STEADY_L_MIN, TICK_S};
use crate::world::hot_site::HotSite;
use creeer_materials::MaterialTable;
use creeer_materials::species::R;
use creeer_sim::carry;
use creeer_sim::chamber::{Chamber, ChamberDrive, ChamberGeom, Station};
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::hearth::{Hearth, HearthConfig, HearthLump, Port};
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

// --- The hand chamber (step-5 reference build restated) ---
const CH_L: f64 = 0.75;
const CH_W: f64 = 0.35;
const CH_GRIP: f64 = 0.68;
const CH_CLOSED: f64 = 0.02;
const CH_OPEN: f64 = 0.20;
/// One pumping cycle (s) and its opening phase (s): 26 strokes/min,
/// step 5's sustained-pumping rig (research 2.5: 20-30 strokes/min).
const CYCLE_S: f64 = 2.28;
const OPEN_S: f64 = 0.456;
/// Top board mass (kg): pointed outline x 25 mm spruce at 500 kg/m3.
const BOARD_KG: f64 = 0.5 * CH_L * CH_W * 0.025 * 500.0;

fn chamber_geom(d: &Densities) -> ChamberGeom {
    let seam = d
        .material("leather")
        .expect("leather row")
        .membrane
        .expect("leather is a membrane skin")
        .seam_conductance_per_m;
    let stations: Vec<Station> = (0..5)
        .map(|i| Station {
            along_m: CH_L * i as f64 / 4.0,
            width_m: CH_W * (CH_L * i as f64 / 4.0) / CH_L,
        })
        .collect();
    ChamberGeom::wedge(
        stations,
        CH_L,
        CH_GRIP,
        5e-4,
        Port {
            area_m2: PI * 0.01 * 0.01,
            discharge_coeff: 0.62,
        },
        Port {
            area_m2: PI * 0.025 * 0.025,
            discharge_coeff: 0.62,
        },
        seam,
        AMBIENT_K,
    )
}

/// The hand's meant tip gap over one cycle (trapezoidal-velocity
/// squeeze, step 5's `hand_target`): where the hand means the board
/// to be, never the board's pose itself.
fn hand_target(t: f64) -> (f64, f64) {
    const RAMP: f64 = 0.1;
    let seg = |x: f64| -> (f64, f64) {
        let v_peak = 1.0 / (1.0 - RAMP);
        if x < RAMP {
            (0.5 * v_peak * x * x / RAMP, v_peak * x / RAMP)
        } else if x < 1.0 - RAMP {
            (0.5 * v_peak * RAMP + v_peak * (x - RAMP), v_peak)
        } else {
            let s = x - (1.0 - RAMP);
            (
                1.0 - 0.5 * v_peak * RAMP * (1.0 - s / RAMP) * (1.0 - s / RAMP),
                v_peak * (1.0 - s / RAMP),
            )
        }
    };
    let phase = t.rem_euclid(CYCLE_S);
    if phase < OPEN_S {
        let (p, d) = seg(phase / OPEN_S);
        (
            CH_CLOSED + (CH_OPEN - CH_CLOSED) * p,
            (CH_OPEN - CH_CLOSED) * d / OPEN_S,
        )
    } else {
        let (p, d) = seg((phase - OPEN_S) / (CYCLE_S - OPEN_S));
        (
            CH_OPEN + (CH_CLOSED - CH_OPEN) * p,
            (CH_OPEN - CH_CLOSED) * d / (CYCLE_S - OPEN_S),
        )
    }
}

/// One hand pushing (step 5's `hand_drive`): the ADR-0036 grip law's
/// numbers, one hand's force cap, the top board's weight referred to
/// the tip-gap coordinate (centre of mass at 2L/3 on a pointed board).
fn hand_drive(target: f64, velocity: f64) -> ChamberDrive {
    let w = 2.0 * PI * carry::GRIP_HZ;
    ChamberDrive {
        target_drive_m: target,
        target_velocity_m_s: velocity,
        grip_stiffness_n_per_m: BOARD_KG * w * w,
        grip_damping_n_s_per_m: 2.0 * BOARD_KG * w,
        grip_force_cap_n: 0.5 * carry::STRENGTH,
        bias_n: -BOARD_KG * 9.806_65 * (2.0 / 3.0),
        downstream_gauge_pa: 0.0,
        ambient_pressure_pa: AMBIENT_PA,
    }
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
                    min_fraction = min_fraction.min(site.charge_bulk().phase_fraction_solid);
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
            mean_l_min,
            peak_bed_any_c: peak_any - 273.15,
        },
        tick_ms,
    )
}
