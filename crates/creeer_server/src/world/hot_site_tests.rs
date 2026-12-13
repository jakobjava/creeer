//! Hot-site rig tests (G3.2 S2): the fire step-3 rig (20 born-char
//! `charcoal_wood` lumps x 50 g at a stated 950 K lit start, the Ø0.15 m
//! forge top, wall 1.0 W/K, gas 0.02 m3 — `hearth_tests.rs` values with
//! their sources) carrying one stated charge: a 6 cm fired-clay cube
//! crucible (exchange area = all but its top face, 5 x 0.06^2 = 0.018 m2;
//! emissivity 0.9 from the `fired_clay` row) holding bronze. Airflow is
//! rig-stated input data, as in step 3. Charge lag, analytic: at a 1400 K
//! bed and a cold charge the exchange is eps*sigma*A*(T_bed^4 - T_ch^4)
//! ~ 0.9 x 223 kW/m2 x 0.018 m2 ~ 3.6 kW, near the bed's whole booked top
//! radiation (~3.7 kW at that temperature, hence the cap binds only at
//! the peak); linearised about 1200 K the charge time constant is
//! m*cp / (4 eps sigma A T^3) ~ 115 J/K / 6.4 W/K ~ 18 s, so the charge
//! tracks the bed's own minutes-long climb with a lag of tens of seconds.

use super::{HotSite, SLEEP_K};
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::hearth::{Hearth, HearthConfig, HearthLump};
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::Bulk;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;
use std::time::Instant;

const DT: f64 = 0.1;
const RUN_S: f64 = 600.0;
const BED_K0: f64 = 950.0;
const AMBIENT_K: f64 = 293.15;
/// Crucible exchange area (m2): a stated 0.06 m cube, all but its top face.
const EXCHANGE_M2: f64 = 5.0 * 0.06 * 0.06;
const CHARGE_KG: f64 = 0.3;

fn densities() -> Densities {
    static D: std::sync::OnceLock<Densities> = std::sync::OnceLock::new();
    D.get_or_init(|| Densities::from_data(&creeer_data::Data::base()).expect("packs load"))
        .clone()
}

fn rig_config() -> HearthConfig {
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

/// The step-3 bed at `bed_k`, the stated cube crucible, a bronze charge.
fn rig(airflow_l_min: f64, bed_k: f64, charge_kg: f64, charge_k: f64) -> (HotSite, Densities) {
    rig_bed(
        "charcoal_wood",
        1.0,
        airflow_l_min,
        bed_k,
        charge_kg,
        charge_k,
    )
}

/// As [`rig`] on another bed material at `charred` (the virgin-wood CO
/// sweep: volatile CO is the smoulder's CO source, born char books its
/// carbon straight to CO2).
fn rig_bed(
    bed_id: &str,
    charred: f64,
    airflow_l_min: f64,
    bed_k: f64,
    charge_kg: f64,
    charge_k: f64,
) -> (HotSite, Densities) {
    let d = densities();
    let charcoal = d.material(bed_id).expect("bed row");
    let reaction = charcoal.reaction.clone().expect("bed reacts");
    let heat = SolidHeat {
        surface_k: bed_k,
        core_k: bed_k,
        moisture_dry: 0.0,
        charred,
    };
    let radius = equiv_radius(0.05, charcoal.density);
    // The rig's top area split equally over its 20 lumps (step 4 moved
    // the exposed area from the config onto each lump).
    let radiation_area_m2 = std::f64::consts::PI * 0.075 * 0.075 / 20.0;
    let lumps: Vec<HearthLump> = (0..20)
        .map(|_| HearthLump {
            lump: FuelLump::new(0.05, &heat, charcoal, radius),
            radius_m: radius,
            radiation_area_m2,
            velocity_scale: 1.0,
        })
        .collect();
    let hearth = Hearth::new(rig_config(), lumps, reaction, charcoal.emissivity);
    let bronze = d.material("bronze_sn10_cast").expect("bronze row");
    let charge = LiquidPool::from_bulk(Bulk::of(bronze, charge_kg, charge_k));
    let clay = d.material("fired_clay").expect("clay row");
    let site = HotSite::new(
        hearth,
        charge,
        EXCHANGE_M2,
        clay.emissivity,
        airflow_l_min * 1e-3 / 60.0,
    );
    (site, d)
}

struct Arm {
    peak_bed_k: f64,
    final_bed_k: f64,
    final_charge_k: f64,
    max_charge_minus_bed_k: f64,
    t_bed_1000k_s: f64,
    t_charge_1000k_s: f64,
    cum_exhaust_co_mol: f64,
    cum_exhaust_total_mol: f64,
    final_gas_co: f64,
    peak_gas_co: f64,
}

fn run_arm(airflow_l_min: f64) -> Arm {
    run_arm_bed("charcoal_wood", 1.0, airflow_l_min)
}

#[allow(clippy::cast_possible_truncation)] // exact multiples (600 s at 0.1 s)
fn run_arm_bed(bed_id: &str, charred: f64, airflow_l_min: f64) -> Arm {
    let (mut site, d) = rig_bed(bed_id, charred, airflow_l_min, BED_K0, CHARGE_KG, AMBIENT_K);
    let table = d.materials().clone();
    let steps = (RUN_S / DT).round() as usize;
    let mut arm = Arm {
        peak_bed_k: site.bed_temperature_k(),
        final_bed_k: 0.0,
        final_charge_k: 0.0,
        max_charge_minus_bed_k: f64::MIN,
        t_bed_1000k_s: f64::INFINITY,
        t_charge_1000k_s: f64::INFINITY,
        cum_exhaust_co_mol: 0.0,
        cum_exhaust_total_mol: 0.0,
        final_gas_co: 0.0,
        peak_gas_co: 0.0,
    };
    for i in 0..steps {
        let out = site.step(DT, &table);
        let t = (i as f64 + 1.0) * DT;
        arm.peak_bed_k = arm.peak_bed_k.max(out.bed_temperature_k);
        arm.max_charge_minus_bed_k = arm
            .max_charge_minus_bed_k
            .max(out.charge_temperature_k - out.bed_temperature_k);
        if out.bed_temperature_k >= 1000.0 && arm.t_bed_1000k_s.is_infinite() {
            arm.t_bed_1000k_s = t;
        }
        if out.charge_temperature_k >= 1000.0 && arm.t_charge_1000k_s.is_infinite() {
            arm.t_charge_1000k_s = t;
        }
        arm.cum_exhaust_co_mol += out.exhaust_co_mol;
        arm.cum_exhaust_total_mol += out.exhaust_total_mol;
        arm.final_bed_k = out.bed_temperature_k;
        arm.final_charge_k = out.charge_temperature_k;
        arm.final_gas_co = out.gas_co_mole_fraction;
        arm.peak_gas_co = arm.peak_gas_co.max(out.gas_co_mole_fraction);
    }
    arm
}

#[test]
fn blown_site_bed_in_band_charge_lags_behind_it() {
    let arm = run_arm(300.0);
    println!(
        "300 L/min: peak bed {:.0} C, final bed {:.0} C, final charge {:.0} C, \
         t_bed1000 {:.0} s, t_charge1000 {:.0} s, max excess {:.2} K",
        arm.peak_bed_k - 273.15,
        arm.final_bed_k - 273.15,
        arm.final_charge_k - 273.15,
        arm.t_bed_1000k_s,
        arm.t_charge_1000k_s,
        arm.max_charge_minus_bed_k,
    );
    // The step-3 band (ADR-0065 measured 1135 C at 300 L/min on this rig;
    // the positive exchange intercepts booked radiation, so the bed path
    // is the rig's own).
    let peak_c = arm.peak_bed_k - 273.15;
    assert!(
        (1050.0..=1350.0).contains(&peak_c),
        "peak bed {peak_c:.0} C in the 1050-1350 C band"
    );
    // The charge lags the bed on both limbs: it cannot pass the bed while
    // the bed climbs (net radiation vanishes as the two meet), and on the
    // cooling limb it stays hotter by tau x cooling-rate — measured
    // 5.4 K against tau ~18 s, pinned at 20 K (the same lag physics with
    // margin for the melt interval's effective capacity, not a fit).
    assert!(
        arm.max_charge_minus_bed_k <= 20.0,
        "charge excess over bed is lag-only (max {:.2} K)",
        arm.max_charge_minus_bed_k
    );
    assert!(
        arm.t_charge_1000k_s > arm.t_bed_1000k_s,
        "charge crosses 1000 K after the bed ({} s vs {} s)",
        arm.t_charge_1000k_s,
        arm.t_bed_1000k_s
    );
    let lag = arm.t_charge_1000k_s - arm.t_bed_1000k_s;
    assert!(
        lag < 300.0,
        "1000 K lag {lag:.0} s inside the analytic band (tau ~18 s at 1200 K, \
         widened for the bed's own climb and the melt interval)"
    );
    assert!(
        arm.final_charge_k > 1000.0,
        "charge ends hot ({:.0} K)",
        arm.final_charge_k
    );
}

#[test]
fn starved_air_smoulders_and_co_rises() {
    // Two measured mechanisms, asserted on the beds that carry them (the
    // split and its reason are recorded in ADR-0056's addendum):
    // - the born-char bed (the step-3 rig bed): starved air smoulders it
    //   below 700 C. Its CO is the high-temperature Boudouard channel —
    //   measured exhaust CO fraction ~1e-16 at 10 L/min rising to ~5e-10
    //   at 300 L/min (hotter, not starved): a well-mixed parcel cannot be
    //   hot and reducing at once on char alone, because oxidation is its
    //   only heat source (ADR-0065's stated one-parcel limit).
    // - a virgin wood bed: pyrolysis volatiles carry CO into the parcel;
    //   starved of oxygen they leave unburnt — measured cumulative exhaust
    //   CO fraction 0.145 at 10 L/min vs 0.042 at 300 L/min, gas CO 0.13
    //   vs ~0. This is the smouldering-fire CO a player sees. Zero flow
    //   books no exhaust parcel (ADR-0065 displacement), so comparisons
    //   run at 10 L/min against the blown 300.
    let zero = run_arm(0.0);
    let starved_char = run_arm(10.0);
    let virgin_starved = run_arm_bed("spruce_c24", 0.0, 10.0);
    let virgin_blown = run_arm_bed("spruce_c24", 0.0, 300.0);
    let frac = |a: &Arm| a.cum_exhaust_co_mol / a.cum_exhaust_total_mol.max(1e-30);
    println!(
        "char zero peak {:.0} C, char 10 L/min peak {:.0} C; virgin 10 L/min exhaust \
         CO frac {:.3} (gas CO {:.3}), virgin 300 L/min frac {:.3} (gas CO {:.3e})",
        zero.peak_bed_k - 273.15,
        starved_char.peak_bed_k - 273.15,
        frac(&virgin_starved),
        virgin_starved.final_gas_co,
        frac(&virgin_blown),
        virgin_blown.final_gas_co,
    );
    assert!(
        zero.peak_bed_k - 273.15 < 700.0,
        "zero-flow char bed smoulders below 700 C (peak {:.0} C)",
        zero.peak_bed_k - 273.15
    );
    assert!(
        starved_char.peak_bed_k - 273.15 < 700.0,
        "near-starved char bed smoulders below 700 C (peak {:.0} C)",
        starved_char.peak_bed_k - 273.15
    );
    assert!(
        frac(&virgin_starved) > 2.0 * frac(&virgin_blown),
        "exhaust CO fraction rises starved ({:.3}) vs blown ({:.3}) on volatile fuel",
        frac(&virgin_starved),
        frac(&virgin_blown)
    );
    assert!(
        virgin_starved.final_gas_co > 0.05
            && virgin_starved.final_gas_co > virgin_blown.final_gas_co + 0.05,
        "gas parcel stays CO-rich starved ({:.3}) vs blown ({:.3e})",
        virgin_starved.final_gas_co,
        virgin_blown.final_gas_co
    );
    assert!(
        virgin_starved.peak_gas_co > 0.1,
        "starved virgin parcel CO peaks clearly (measured {:.3})",
        virgin_starved.peak_gas_co
    );
}

#[test]
#[allow(clippy::cast_possible_truncation)] // exact multiples (600 s at 0.1 s)
fn ten_minute_energy_ledger_closes() {
    let (mut site, d) = rig(300.0, BED_K0, CHARGE_KG, AMBIENT_K);
    let table = d.materials().clone();
    let solid0 = site.hearth.solid_sensible_j();
    let gas0 = site.hearth.gas_enthalpy_j();
    let charge0 = site.charge.enthalpy_j(&table).expect("bronze curve");
    let (mut air, mut exh, mut rad, mut wall, mut corr, mut exch_pos) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for _ in 0..((RUN_S / DT).round() as usize) {
        let out = site.step(DT, &table);
        air += out.air_enthalpy_j;
        exh += out.exhaust_enthalpy_j;
        rad += out.radiation_j;
        wall += out.wall_loss_j;
        corr += out.transfer_correction_j;
        exch_pos += out.exchange_j.max(0.0);
    }
    let d_solid = site.hearth.solid_sensible_j() - solid0;
    let d_gas = site.hearth.gas_enthalpy_j() - gas0;
    let d_charge = site.charge.enthalpy_j(&table).expect("bronze curve") - charge0;
    // The identity in hot_site.rs's module docs, rearranged so the books
    // (air in, exhaust out, the chemical-basis correction) stand against
    // the storage rises plus the named losses.
    let stored = d_solid + d_gas + d_charge;
    let books = air - exh - rad - wall + corr + exch_pos;
    let scale = air.abs().max(stored.abs()).max(1.0);
    let rel = (stored - books).abs() / scale;
    println!(
        "ledger: dSolid {d_solid:.3} dGas {d_gas:.3} dCharge {d_charge:.3} \
         air {air:.3} exh {exh:.3} rad {rad:.3} wall {wall:.3} corr {corr:.3} \
         exch+ {exch_pos:.3} rel {rel:.3e}"
    );
    assert!(
        rel <= 1e-6,
        "energy ledger closes to 1e-6 relative (measured {rel:.3e})"
    );
    assert!(
        d_charge > 0.0,
        "the charge gained the intercepted radiation"
    );
}

#[test]
fn cold_site_sleeps_bit_identical() {
    let (mut site, d) = rig(300.0, 300.0, CHARGE_KG, 300.0);
    let table = d.materials().clone();
    assert!(site.bed_temperature_k() < SLEEP_K && site.charge_temperature_k() < SLEEP_K);
    let before = (
        site.hearth.bed_temperature_k().to_bits(),
        site.hearth.gas.temperature_k.to_bits(),
        site.charge.bulk().temperature.to_bits(),
        site.charge.bulk().phase_fraction_solid.to_bits(),
        site.charge.bulk().mass.to_bits(),
    );
    for _ in 0..100 {
        let out = site.step(DT, &table);
        assert!(out.asleep, "a cold site sleeps even with airflow stated");
        assert_eq!(out.exchange_j, 0.0);
    }
    let after = (
        site.hearth.bed_temperature_k().to_bits(),
        site.hearth.gas.temperature_k.to_bits(),
        site.charge.bulk().temperature.to_bits(),
        site.charge.bulk().phase_fraction_solid.to_bits(),
        site.charge.bulk().mass.to_bits(),
    );
    assert_eq!(before, after, "sleep leaves the state bit-identical");
}

#[test]
fn sensible_exchange_round_trips_a_lump() {
    // The bed-refund accessor: sensible enthalpy moves by exactly the
    // stated joules and the temperature returns on the row curve.
    let d = densities();
    let row = d.material("charcoal_wood").expect("charcoal row");
    let heat = SolidHeat {
        surface_k: 950.0,
        core_k: 950.0,
        moisture_dry: 0.0,
        charred: 1.0,
    };
    let radius = equiv_radius(0.05, row.density);
    let mut lump = FuelLump::new(0.05, &heat, row, radius);
    let (j0, t0) = (lump.sensible_joules(), lump.temperature_k());
    lump.add_sensible_j(-1000.0);
    assert!(lump.temperature_k() < t0, "heat out cools the lump");
    lump.add_sensible_j(1000.0);
    assert!(
        (lump.temperature_k() - t0).abs() < 1e-6,
        "temperature returns on the curve ({} vs {t0})",
        lump.temperature_k()
    );
    let rel = (lump.sensible_joules() - j0).abs() / j0.abs();
    assert!(rel <= 1e-9, "sensible enthalpy round-trips (rel {rel:.3e})");
}

#[test]
fn four_sites_step_far_inside_the_budget() {
    // Perf measurement (research section 4: <=0.3 ms/site, <=1.2 ms for
    // four): measured and printed for AGENT_REPORT; the assert is a loose
    // sanity bound (10x budget) because this machine runs parallel agents
    // and the queue's load is not the site's cost.
    let d = densities();
    let table = d.materials().clone();
    let mut sites: Vec<HotSite> = (0..4)
        .map(|_| rig(300.0, BED_K0, CHARGE_KG, AMBIENT_K).0)
        .collect();
    for s in &mut sites {
        for _ in 0..20 {
            s.step(DT, &table);
        }
    }
    let rounds = 200usize;
    let start = Instant::now();
    for _ in 0..rounds {
        for s in &mut sites {
            s.step(DT, &table);
        }
    }
    let ms = start.elapsed().as_secs_f64() * 1e3 / rounds as f64;
    println!("four-site step: {ms:.3} ms per 4-site 0.1 s step (budget 1.2 ms)");
    assert!(
        ms < 12.0,
        "four-site step {ms:.3} ms inside 10x the 1.2 ms budget"
    );
}
