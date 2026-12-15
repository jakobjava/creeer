//! Step-3 ledgers and checks (research section 8 step 3): carbon closure
//! to 1e-9 and energy closure to 1e-6 over the sweep rig, a dt check, and
//! proof the lumps no longer see an infinite stream. Split from
//! `hearth_tests` for the 400-line limit.

use crate::fuel::{FuelLump, equiv_radius};
use crate::fuel_tests::mat;
use crate::hearth::{Hearth, HearthLump, oxygen_moles};
use crate::hearth_tests::{
    DT, DURATION_S, build_hearth, flow_m3_s, rig_config, run_arm, steps_for,
};
use crate::heat_state::SolidHeat;
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::R;

/// A virgin-spruce hearth by the step-3 rig geometry (minor 1 probe):
/// `n` virgin lumps of `mass` kg at `temp_k`, oven-dry, uncharred.
fn virgin_hearth(n: usize, mass: f64, temp_k: f64) -> Hearth {
    let material = mat("spruce_c24");
    let reaction = material.reaction.clone().expect("spruce reacts");
    let heat = SolidHeat {
        surface_k: temp_k,
        core_k: temp_k,
        moisture_dry: 0.0,
        charred: 0.0,
    };
    let radius = equiv_radius(mass, material.density);
    let top = std::f64::consts::PI * 0.075 * 0.075;
    let lumps: Vec<HearthLump> = (0..n)
        .map(|_| HearthLump {
            lump: FuelLump::new(mass, &heat, &material, radius),
            radiation_area_m2: top / n as f64,
            velocity_scale: 1.0,
            radius_m: radius,
        })
        .collect();
    Hearth::new(rig_config(), lumps, reaction, material.emissivity)
}

#[test]
fn virgin_lump_carbon_ledger_closes_every_step() {
    // Minor 1: only the proxy volatile split was booked into the gas, so
    // secondary-loss carbon (in `volatile_elements` only) leaked from the
    // virgin-lump carbon ledger (~14 % of the carbon that left). This
    // rig pyrolyses virgin spruce at a lit 773 K start under airflow, so
    // the peak rises on reaction heat and secondary loss is charged.
    // The same run checks the oxygen ledger (minor 3's bookkeeping on a
    // virgin charge: solid O is the virgin oxygen left, gas O the
    // parcel, exhaust O booked out, air O booked in), the energy ledger
    // to 1e-6, the breathing volume (minor 5) and the volatile burn
    // rate (minor 6). Worst-relative residuals are asserted at the end
    // so a failure prints the whole run's worst, not step 1's.
    let material = mat("spruce_c24");
    let e_o = material.reaction.expect("spruce reacts").elements.oxygen;
    let m_o = atomic_weight(8) * 1e-3;
    let mut hearth = virgin_hearth(10, 0.5, 773.15);
    let initial_c = hearth.solid_carbon_mol() + hearth.gas.carbon_moles(&hearth.sys);
    let solid_o = |h: &Hearth| -> f64 {
        h.lumps
            .iter()
            .map(|x| x.lump.virgin_kg() * e_o)
            .sum::<f64>()
            / m_o
    };
    let initial_o = solid_o(&hearth) + oxygen_moles(&hearth.sys, &hearth.gas.moles);
    let h_solid0 = hearth.solid_sensible_j();
    let h_gas0 = hearth.gas_enthalpy_j();
    let q = flow_m3_s(100.0);
    let (mut exhaust_c, mut exhaust_o, mut air_o) = (0.0, 0.0, 0.0);
    let (mut air_e, mut exh_e, mut rad_e, mut wall_e, mut corr_e) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut worst_c, mut worst_o, mut worst_v, mut max_burn) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for _ in 0..3000 {
        let out = hearth.step(DT, q);
        exhaust_c += out.exhaust_carbon_mol;
        exhaust_o += out.exhaust_oxygen_mol;
        air_o += 2.0 * out.air_in_mol * 0.21;
        air_e += out.air_enthalpy_j;
        exh_e += out.exhaust_enthalpy_j;
        rad_e += out.radiation_j;
        wall_e += out.wall_loss_j;
        corr_e += out.transfer_correction_j;
        let burn_expect = out.volatile_mol / DT;
        assert!(
            (out.volatile_burn_mol_s - burn_expect).abs() <= 1e-12 * burn_expect.max(1.0),
            "volatile burn rate {} vs fed/dt {burn_expect}",
            out.volatile_burn_mol_s
        );
        max_burn = max_burn.max(out.volatile_burn_mol_s);
        let accounted_c =
            hearth.solid_carbon_mol() + hearth.gas.carbon_moles(&hearth.sys) + exhaust_c;
        worst_c = worst_c.max((accounted_c - initial_c).abs() / initial_c);
        let accounted_o =
            solid_o(&hearth) + oxygen_moles(&hearth.sys, &hearth.gas.moles) + exhaust_o;
        worst_o = worst_o.max((accounted_o - initial_o - air_o).abs() / initial_o.max(1.0));
        let expect_v = hearth.gas.gas_moles(&hearth.sys) * R * hearth.gas.temperature_k
            / hearth.gas.pressure_pa;
        worst_v = worst_v.max((hearth.gas.volume_m3 - expect_v).abs() / expect_v.max(1e-30));
    }
    let d_solid = hearth.solid_sensible_j() - h_solid0;
    let d_gas = hearth.gas_enthalpy_j() - h_gas0;
    let booked = air_e - exh_e - rad_e - wall_e + corr_e;
    let scale = air_e.abs() + exh_e.abs() + rad_e.abs() + wall_e.abs() + corr_e.abs();
    let rel_e = ((d_solid + d_gas) - booked).abs() / scale.max(1.0);
    println!(
        "virgin ledgers: worst carbon rel {worst_c:e}, worst oxygen rel {worst_o:e}, \
         worst volume rel {worst_v:e}, energy rel {rel_e:e}, max volatile burn {max_burn:.4} mol/s"
    );
    assert!(worst_c <= 1e-9, "carbon ledger worst rel {worst_c:e}");
    assert!(worst_o <= 1e-9, "oxygen ledger worst rel {worst_o:e}");
    assert!(worst_v <= 1e-12, "parcel volume worst rel {worst_v:e}");
    assert!(rel_e <= 1e-6, "energy ledger rel {rel_e:e}");
    assert!(max_burn > 0.0, "volatiles burned during the run");
}

#[test]
fn oxygen_ledger_closes_when_the_parcel_empties() {
    // Minor 3: many lumps at a large dt against a trickle of air empties
    // the parcel's O2 in the first step. Pre-fix the debit clamped at
    // the inventory while CO2 booked in full, creating oxygen atoms.
    // Gas-parcel book (born char carries no solid oxygen): initial gas
    // O + air O in = held gas O + exhaust O out, every step.
    let mut hearth = build_hearth(24);
    let initial_o = oxygen_moles(&hearth.sys, &hearth.gas.moles);
    let q = flow_m3_s(10.0);
    let dt = 2.0;
    let (mut air_o, mut exhaust_o, mut worst) = (0.0, 0.0, 0.0f64);
    for _ in 0..60 {
        let out = hearth.step(dt, q);
        air_o += 2.0 * out.air_in_mol * 0.21;
        exhaust_o += out.exhaust_oxygen_mol;
        let held = oxygen_moles(&hearth.sys, &hearth.gas.moles);
        worst = worst.max((held + exhaust_o - initial_o - air_o).abs() / initial_o);
    }
    println!(
        "oxygen-starved rig: worst O rel {worst:e} over 60 steps at dt {dt} s, \
         bed now {:.0} K",
        hearth.bed_temperature_k()
    );
    assert!(worst <= 1e-9, "oxygen ledger worst rel {worst:e}");
}

#[test]
fn carbon_ledger_closes_every_step_of_a_sweep_arm() {
    // Initial carbon = solid char carbon (pure C book) + gas inventory
    // carbon (0: still air) + cumulative exhaust carbon, at every step.
    let (arm0, mut hearth) = run_arm(0.0, DT, 0.0, crate::hearth_tests::N_LUMPS);
    let _ = arm0;
    let initial = hearth.solid_carbon_mol() + hearth.gas.carbon_moles(&hearth.sys);
    let q = flow_m3_s(300.0);
    let mut exhaust_c = 0.0;
    let steps = steps_for(DURATION_S, DT);
    for i in 0..steps {
        let out = hearth.step(DT, q);
        exhaust_c += out.exhaust_carbon_mol;
        let accounted =
            hearth.solid_carbon_mol() + hearth.gas.carbon_moles(&hearth.sys) + exhaust_c;
        let rel = (accounted - initial).abs() / initial;
        assert!(
            rel <= 1e-9,
            "step {}: carbon accounted {accounted:.9} mol vs initial {initial:.9} (rel {rel:e})",
            i + 1
        );
    }
    println!(
        "carbon ledger: initial {initial:.6} mol, exhaust {exhaust_c:.6} mol, \
         solid now {:.6} mol, gas now {:.6} mol",
        hearth.solid_carbon_mol(),
        hearth.gas.carbon_moles(&hearth.sys)
    );
}

#[test]
fn energy_ledger_closes_with_named_terms_only() {
    // dH_solid + dH_gas = air_in - exhaust_out - radiation - wall
    // + transfer_correction (the row-curve/chem-curve basis difference,
    // booked step by step by the hearth, see HearthOutput). Terms are
    // summed only from the outputs; states from the hearth's own books.
    let (_, mut hearth) = run_arm(0.0, DT, 0.0, crate::hearth_tests::N_LUMPS);
    let h_solid0 = hearth.solid_sensible_j();
    let h_gas0 = hearth.gas_enthalpy_j();
    let q = flow_m3_s(300.0);
    let (mut air, mut exh, mut rad, mut wall, mut corr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let steps = steps_for(DURATION_S, DT);
    for _ in 0..steps {
        let out = hearth.step(DT, q);
        air += out.air_enthalpy_j;
        exh += out.exhaust_enthalpy_j;
        rad += out.radiation_j;
        wall += out.wall_loss_j;
        corr += out.transfer_correction_j;
    }
    let d_solid = hearth.solid_sensible_j() - h_solid0;
    let d_gas = hearth.gas_enthalpy_j() - h_gas0;
    let booked = air - exh - rad - wall + corr;
    let actual = d_solid + d_gas;
    let scale = air.abs() + exh.abs() + rad.abs() + wall.abs() + corr.abs() + actual.abs();
    let rel = (actual - booked).abs() / scale;
    assert!(
        rel <= 1e-6,
        "energy: state change {actual:.3} J vs booked {booked:.3} J \
         (air {air:.3}, exh {exh:.3}, rad {rad:.3}, wall {wall:.3}, corr {corr:.3}; rel {rel:e})"
    );
    println!(
        "energy ledger: dSolid {d_solid:.0} J, dGas {d_gas:.0} J, air {air:.0}, \
         exh {exh:.0}, rad {rad:.0}, wall {wall:.0}, corr {corr:.0}, rel {rel:e}"
    );
}

#[test]
fn sweep_arm_agrees_across_step_sizes() {
    // dt 0.05 vs 0.2 s on the 300 L/min arm: peaks within 5 % (the stated
    // band; the split is first-order in the links, second-order nowhere,
    // and the parcel reaction itself is step-exact at fixed enthalpy).
    let (fine, _) = run_arm(300.0, 0.05, DURATION_S, crate::hearth_tests::N_LUMPS);
    let (coarse, _) = run_arm(300.0, 0.2, DURATION_S, crate::hearth_tests::N_LUMPS);
    let rel = (fine.peak_bed_k - coarse.peak_bed_k).abs() / fine.peak_bed_k;
    println!(
        "dt check 300 L/min: peak bed {:.1} K (dt 0.05) vs {:.1} K (dt 0.2), \
         char left {:.4} vs {:.4} kg",
        fine.peak_bed_k, coarse.peak_bed_k, fine.char_left_kg, coarse.char_left_kg
    );
    assert!(rel <= 0.05, "peak beds rel diff {rel:.4} (band 0.05)");
}

#[test]
fn a_second_lump_sharing_the_gas_oxidises_slower() {
    // Oxygen depletion is real (brief test 5, either formulation): at fixed
    // 300 L/min over 600 s, doubling the bed on the same gas parcel must
    // cut the per-lump burn (the O2 supply is finite, and at the peak the
    // burn runs at a large fraction of it), and the parcel's O2 mole
    // fraction must fall far below the inflow 0.21 while the bed burns —
    // the lumps no longer see an infinite stream.
    let (bed12, _) = run_arm(300.0, DT, DURATION_S, 12);
    let (bed24, _) = run_arm(300.0, DT, DURATION_S, 24);
    let per12 = (12.0 * 0.05 - bed12.char_left_kg) / 12.0;
    let per24 = (24.0 * 0.05 - bed24.char_left_kg) / 24.0;
    let (arm100, _) = run_arm(100.0, DT, DURATION_S, crate::hearth_tests::N_LUMPS);
    let (arm300, _) = run_arm(300.0, DT, DURATION_S, crate::hearth_tests::N_LUMPS);
    let (arm900, _) = run_arm(900.0, DT, DURATION_S, crate::hearth_tests::N_LUMPS);
    println!(
        "depletion: per-lump burn over 600 s at 300 L/min: {per12:.5} kg (12 lumps) \
         vs {per24:.5} kg (24 lumps); min gas O2 fraction {min300:.4} at 300 L/min, \
         {min100:.4} at 100, {min900:.4} at 900 (inflow 0.21)",
        min300 = arm300.min_o2_fraction,
        min100 = arm100.min_o2_fraction,
        min900 = arm900.min_o2_fraction
    );
    let shared_slower = per24 < 0.9 * per12;
    let o2_depleted =
        arm300.min_o2_fraction < 0.10 && arm100.min_o2_fraction < arm900.min_o2_fraction;
    assert!(
        shared_slower || o2_depleted,
        "depletion not felt: per-lump burn {per12:.5} (12) vs {per24:.5} (24) kg; \
         min O2 {:.4} (300 L/min), {:.4} (100), {:.4} (900)",
        arm300.min_o2_fraction,
        arm100.min_o2_fraction,
        arm900.min_o2_fraction
    );
}

#[test]
fn stratified_hearth_stays_finite_over_a_long_burn() {
    // T1 (bloomery long-burn finiteness, ADR-0056 S4 addendum): the
    // stratified rig (4 layers, 80 x 50 g born-char lumps = 4 kg bed)
    // at 300 L/min for a full hour — the envelope the S3 sweeps
    // measured diverging non-finite at 2381 s (bed readings past
    // 3400 C, one exhausted lump at 12148 K, layer gas moles grown
    // 0.2 -> 39 mol), far inside the bloomery rig's multi-hour
    // envelope. Every step must stay finite (bed mean, gas, every
    // lump), the bed mean must stay under the adiabatic ceiling
    // for charcoal in air (~2270 K theoretical; 2100 K stated here
    // with the rig's wall/radiation losses), and the energy ledger
    // (dSolid + dGas = air - exh - rad - wall + correction, the
    // shipped identity) must close to 1e-6 relative over the hour.
    let mut h = build_hearth(80).with_layer_count(4);
    let q = flow_m3_s(300.0);
    let h_solid0 = h.solid_sensible_j();
    let h_gas0 = h.gas_enthalpy_j();
    let (mut air_e, mut exh_e, mut rad_e, mut wall_e, mut corr_e) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut peak_bed = h.bed_temperature_k();
    for i in 0..steps_for(3600.0, DT) {
        let out = h.step(DT, q);
        air_e += out.air_enthalpy_j;
        exh_e += out.exhaust_enthalpy_j;
        rad_e += out.radiation_j;
        wall_e += out.wall_loss_j;
        corr_e += out.transfer_correction_j;
        peak_bed = peak_bed.max(out.bed_temperature_k);
        assert!(
            out.bed_temperature_k.is_finite()
                && out.gas_temperature_k.is_finite()
                && h.lumps.iter().all(|x| x.lump.temperature_k().is_finite())
                && out.bed_temperature_k <= 2100.0,
            "long burn diverged at step {i} (t={:.0} s, bed {:.1} K)",
            (i + 1) as f64 * DT,
            out.bed_temperature_k
        );
    }
    let d_solid = h.solid_sensible_j() - h_solid0;
    let d_gas = h.gas_enthalpy_j() - h_gas0;
    let actual = d_solid + d_gas;
    let booked = air_e - exh_e - rad_e - wall_e + corr_e;
    let scale = [actual, booked, air_e, exh_e, rad_e, wall_e, corr_e]
        .iter()
        .map(|v| v.abs())
        .fold(0.0f64, f64::max)
        .max(1.0);
    let rel = (actual - booked).abs() / scale;
    let max_layer_mol = h
        .layers
        .iter()
        .map(|l| l.gas_moles(&h.sys))
        .fold(0.0f64, f64::max);
    println!(
        "long burn: peak bed {peak_bed:.0} K, final bed {:.0} K, max layer gas {:.3} mol, \
         energy rel residual {rel:e}",
        h.bed_temperature_k(),
        max_layer_mol
    );
    assert!(
        rel <= 1e-6,
        "energy ledger over the hour: state change {actual:.1} J vs booked {booked:.1} J \
         (rel {rel:e})"
    );
    assert!(
        max_layer_mol.is_finite(),
        "layer gas inventories stay finite (max {max_layer_mol:.3} mol; accumulation \
         drift past the shipped 600 s window is a recorded limit, ADR-0056 S4)"
    );
}

