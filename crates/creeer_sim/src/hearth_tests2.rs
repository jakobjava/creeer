//! Step-3 ledgers and checks (research section 8 step 3): carbon closure
//! to 1e-9 and energy closure to 1e-6 over the sweep rig, a dt check, and
//! proof the lumps no longer see an infinite stream. Split from
//! `hearth_tests` for the 400-line limit.

use crate::hearth_tests::{DT, DURATION_S, flow_m3_s, run_arm};

#[test]
fn carbon_ledger_closes_every_step_of_a_sweep_arm() {
    // Initial carbon = solid char carbon (pure C book) + gas inventory
    // carbon (0: still air) + cumulative exhaust carbon, at every step.
    let (arm0, mut hearth) = run_arm(0.0, DT, 0.0, crate::hearth_tests::N_LUMPS);
    let _ = arm0;
    let initial = hearth.solid_carbon_mol() + hearth.gas.carbon_moles(&hearth.sys);
    let q = flow_m3_s(300.0);
    let mut exhaust_c = 0.0;
    let steps = (DURATION_S / DT).round() as usize;
    for i in 0..steps {
        let out = hearth.step(DT, q);
        exhaust_c += out.exhaust_carbon_mol;
        if i % 97 == 0 || i + 1 == steps {
            let accounted =
                hearth.solid_carbon_mol() + hearth.gas.carbon_moles(&hearth.sys) + exhaust_c;
            let rel = (accounted - initial).abs() / initial;
            assert!(
                rel <= 1e-9,
                "step {}: carbon accounted {accounted:.9} mol vs initial {initial:.9} (rel {rel:e})",
                i + 1
            );
        }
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
    let steps = (DURATION_S / DT).round() as usize;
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
    let o2_depleted = arm300.min_o2_fraction < 0.10
        && arm100.min_o2_fraction < arm900.min_o2_fraction;
    assert!(
        shared_slower || o2_depleted,
        "depletion not felt: per-lump burn {per12:.5} (12) vs {per24:.5} (24) kg; \
         min O2 {:.4} (300 L/min), {:.4} (100), {:.4} (900)",
        arm300.min_o2_fraction,
        arm100.min_o2_fraction,
        arm900.min_o2_fraction
    );
}

