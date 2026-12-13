//! Step-3 ledgers and checks (research section 8 step 3): carbon closure
//! to 1e-9 and energy closure to 1e-6 over the sweep rig, a dt check, and
//! proof the lumps no longer see an infinite stream. Split from
//! `hearth_tests` for the 400-line limit; the spike bench (parcel vs
//! `Reactor`, deleted with the loser) also lives here.

use crate::hearth::GasMethod;
use crate::hearth_tests::{DT, DURATION_S, flow_m3_s, run_arm};

#[test]
fn carbon_ledger_closes_every_step_of_a_sweep_arm() {
    // Initial carbon = solid char carbon (pure C book) + gas inventory
    // carbon (0: still air) + cumulative exhaust carbon, at every step.
    let (arm0, mut hearth) = run_arm(0.0, GasMethod::Parcel, DT, 0.0, crate::hearth_tests::N_LUMPS);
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
    let (_, mut hearth) = run_arm(0.0, GasMethod::Parcel, DT, 0.0, crate::hearth_tests::N_LUMPS);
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
    let (fine, _) = run_arm(300.0, GasMethod::Parcel, 0.05, DURATION_S, crate::hearth_tests::N_LUMPS);
    let (coarse, _) = run_arm(300.0, GasMethod::Parcel, 0.2, DURATION_S, crate::hearth_tests::N_LUMPS);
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
    // Oxygen depletion is real: at fixed flow, two identical lumps sharing
    // one gas parcel each burn less than a lone lump (the parcel's O2 is
    // finite), and the gas O2 mole fraction at low flow sits below the
    // high-flow value (exhaust O2 falls as flow falls).
    let flow = 300.0;
    let (one, h_one) = run_arm(flow, GasMethod::Parcel, DT, 300.0, 1);
    let (two, h_two) = run_arm(flow, GasMethod::Parcel, DT, 300.0, 2);
    let per_one = 0.05 - one.char_left_kg;
    let per_two = (0.10 - two.char_left_kg) / 2.0;
    println!(
        "depletion: lone lump burned {per_one:.4} kg, each of two sharing \
         lumps burned {per_two:.4} kg (300 s at {flow:.0} L/min)"
    );
    assert!(
        per_two < 0.9 * per_one,
        "shared-lump burn {per_two:.4} kg vs lone {per_one:.4} kg"
    );
    let (_, h100) = run_arm(100.0, GasMethod::Parcel, DT, 300.0, crate::hearth_tests::N_LUMPS);
    let (_, h900) = run_arm(900.0, GasMethod::Parcel, DT, 300.0, crate::hearth_tests::N_LUMPS);
    let x = |h: &crate::hearth::Hearth| {
        h.gas.mole_fraction(&h.sys, h.sys.index("O2").expect("o2"))
    };
    println!(
        "gas O2 mole fraction after 300 s: {:.4} at 100 L/min vs {:.4} at 900 L/min \
         (lone-lump rig at 300: {:.4}, pair rig: {:.4})",
        x(&h100),
        x(&h900),
        x(&h_one),
        x(&h_two)
    );
    assert!(
        x(&h100) < x(&h900),
        "exhaust-side O2 falls as flow falls: {:.4} vs {:.4}",
        x(&h100),
        x(&h900)
    );
}

/// The step-3 spike bench (research 5.3): identical rig, both gas methods,
/// swept flows, wall-clock per step in release. Ignored in the gate; run
/// with `cargo test -p creeer_sim --release spike -- --ignored --nocapture`.
/// Deleted with the losing method once ADR-0065 records the choice.
#[test]
#[ignore = "spike bench: run manually with --ignored --nocapture"]
fn spike_parcel_vs_reactor_curve_and_cost() {
    for method in [GasMethod::Parcel, GasMethod::Reactor] {
        for flow in [0.0, 100.0, 300.0, 600.0, 900.0] {
            let (arm, _) = run_arm(flow, method, DT, 300.0, crate::hearth_tests::N_LUMPS);
            println!(
                "SPIKE {method:?} flow {flow:4.0} L/min: peak bed {:.0} C, peak gas {:.0} C, \
                 final bed {:.0} C, char left {:.3} kg, {:.1} us/step",
                arm.peak_bed_k - 273.15,
                arm.peak_gas_k - 273.15,
                arm.final_bed_k - 273.15,
                arm.char_left_kg,
                arm.us_per_step
            );
        }
    }
}
