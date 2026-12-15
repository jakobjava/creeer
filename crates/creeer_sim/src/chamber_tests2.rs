//! Chamber tests, part 2 (split for the 400-line limit): worn-bag leak,
//! the piston build on the same law, and the step cost.

use crate::carry;
use crate::chamber::{Chamber, ChamberGeom, MeasuredDrive};
use crate::chamber_tests::{
    DT, P_AMB, T_AIR, U_CLOSED, U_OPEN, hand_drive, hand_target, pump_strokes, reference_geom,
};
use creeer_materials::species::R;
use std::time::Instant;

#[test]
fn a_worn_bag_under_delivers_a_sound_one() {
    let (sound, _) = pump_strokes(
        &mut Chamber::new(reference_geom(), U_CLOSED, P_AMB),
        3.0,
        2.4,
        0.8,
        U_OPEN,
    );
    let mut worn_geom = reference_geom();
    worn_geom.leak_conductance_m3_s_pa *= 10.0;
    let (worn, _) = pump_strokes(
        &mut Chamber::new(worn_geom, U_CLOSED, P_AMB),
        3.0,
        2.4,
        0.8,
        U_OPEN,
    );
    let sound_mean = sound.iter().sum::<f64>() / sound.len() as f64;
    let worn_mean = worn.iter().sum::<f64>() / worn.len() as f64;
    println!("sound {sound_mean:.1} L/stroke, worn (leak x10) {worn_mean:.1} L/stroke");
    assert!(
        worn_mean < 0.9 * sound_mean,
        "worn bag {worn_mean:.1} L must under-deliver sound {sound_mean:.1} L monotonically"
    );
}

#[test]
fn the_same_law_sweeps_a_piston_build() {
    // Law 1: a piston blower is the same chamber with a different volume
    // function — bore area = the wedge's volume coefficient, travel the
    // drive coordinate. Same hand script, same delivery band.
    let mut geom = reference_geom();
    let coeff = geom.volume_per_drive_m2();
    geom = ChamberGeom::piston(
        coeff,
        5e-4,
        geom.nozzle,
        geom.inlet,
        geom.leak_conductance_m3_s_pa,
        T_AIR,
    );
    let mut chamber = Chamber::new(geom, U_CLOSED, P_AMB);
    let (strokes, _) = pump_strokes(&mut chamber, 3.0, 2.4, 0.8, U_OPEN);
    for l in &strokes {
        assert!(
            (5.0..=18.0).contains(l),
            "piston stroke delivered {l:.1} L outside the band"
        );
    }
}

/// `step_at_volume` returns BOOKED-AVERAGE flows: over a step the
/// solver substeps (relative volume change > 20%), the output flow
/// rates must equal the accumulated mole books divided by dt — a
/// hearth join reading the output must not see only the last substep.
#[test]
fn step_at_volume_returns_booked_average_flows() {
    use crate::chamber_tests::{DT, P_AMB, T_AIR, reference_geom};
    let mol_per_m3 = P_AMB / (creeer_materials::species::R * T_AIR);
    let drive = MeasuredDrive {
        grip_force_n: 0.0,
        hand_work_j: 0.0,
        bias_n: 0.0,
        downstream_gauge_pa: 0.0,
        ambient_pressure_pa: P_AMB,
    };
    // Closing slam: volume change guarantees substeps > 1.
    let mut ch = Chamber::new(reference_geom(), 0.10, P_AMB);
    let v_open = ch.volume_m3();
    let before = (ch.nozzle_out_mol, ch.intake_mol, ch.leak_out_mol);
    let out = ch.step_at_volume(DT, ch.geom.dead_volume_m3, &drive);
    let avg = |dmol: f64| dmol / (mol_per_m3 * DT);
    let cases = [
        (
            "nozzle",
            out.nozzle_flow_m3_s,
            avg(ch.nozzle_out_mol - before.0),
        ),
        (
            "intake",
            out.intake_flow_m3_s,
            avg(ch.intake_mol - before.1),
        ),
        ("leak", out.leak_flow_m3_s, avg(ch.leak_out_mol - before.2)),
    ];
    for (name, got, want) in cases {
        let rel = (got - want).abs() / want.abs().max(1e-12);
        assert!(
            rel <= 1e-9,
            "{name}: returned flow {got:.6} vs booked average {want:.6} (rel {rel:.2e})"
        );
    }
    // Opening slam the other way (intake carries the average too).
    let mut ch = Chamber::new(reference_geom(), 0.0, P_AMB);
    let before = (ch.nozzle_out_mol, ch.intake_mol, ch.leak_out_mol);
    let v_shut = ch.volume_m3();
    let _ = v_shut;
    let out = ch.step_at_volume(DT, v_open, &drive);
    for (name, got, want) in [
        (
            "nozzle",
            out.nozzle_flow_m3_s,
            avg(ch.nozzle_out_mol - before.0),
        ),
        (
            "intake",
            out.intake_flow_m3_s,
            avg(ch.intake_mol - before.1),
        ),
        ("leak", out.leak_flow_m3_s, avg(ch.leak_out_mol - before.2)),
    ] {
        let rel = (got - want).abs() / want.abs().max(1e-12);
        assert!(
            rel <= 1e-9,
            "opening {name}: returned {got:.6} vs booked average {want:.6} (rel {rel:.2e})"
        );
    }
}

#[test]
fn the_chamber_step_meets_its_perf_budget() {
    // Research 5.6: the 60 Hz analytic chamber step under 0.01 ms. Best of
    // five 1000-step runs (the machine is shared; the report carries the
    // spread honestly).
    let mut best = f64::MAX;
    let mut samples = Vec::new();
    for _ in 0..5 {
        let mut chamber = Chamber::new(reference_geom(), U_CLOSED, P_AMB);
        let start = Instant::now();
        for i in 0..1000 {
            let t = i as f64 * DT;
            let (target, vel) = hand_target(t, 2.4, 0.8, U_OPEN);
            chamber.step(DT, &hand_drive(target, vel));
        }
        let per = start.elapsed().as_secs_f64() * 1e6 / 1000.0;
        samples.push(per);
        best = best.min(per);
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    println!(
        "chamber step us: min {:.2}, median {:.2}, max {:.2}",
        samples[0], samples[2], samples[4]
    );
    assert!(
        best < 10.0,
        "best chamber step {best:.2} us over the 0.01 ms research budget"
    );
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn pressure_is_earned_by_the_nozzle_curve_never_minted() {
    let geom = reference_geom();
    let mut chamber = Chamber::new(geom.clone(), U_CLOSED, P_AMB);
    let rho = P_AMB * 0.028_965 / (R * T_AIR);
    let mut worst_rel = 0.0f64;
    let mut peak_p = 0.0f64;
    let steps = (3.0 * 2.4 / DT).round() as usize;
    for i in 0..steps {
        let t = i as f64 * DT;
        let (target, vel) = hand_target(t, 2.4, 0.8, U_OPEN);
        // Q from the booked mole accumulator over this step, NOT from
        // the step output's flow: the output flow is computed from the
        // solved pressure in `flows()`, so comparing p against its own
        // curve would be tautological. The book is accumulated
        // independently (Δmol over dt), so p ≤ p_curve(Q_booked) checks
        // that the pressure the force balance earned never exceeds
        // what the delivered air actually needed — minted pressure
        // (p above the curve for the air that left) would fail it.
        let mol_before = chamber.nozzle_out_mol;
        let out = chamber.step(DT, &hand_drive(target, vel));
        peak_p = peak_p.max(out.pressure_pa);
        let q_booked = (chamber.nozzle_out_mol - mol_before) * R * T_AIR / P_AMB / DT;
        if q_booked > 1e-6 {
            // The nozzle curve inverted: the pressure this booked flow needs.
            let v_nozzle = q_booked / (geom.nozzle.discharge_coeff * geom.nozzle.area_m2);
            let p_curve = 0.5 * rho * v_nozzle * v_nozzle;
            let rel = (out.pressure_pa - p_curve).abs() / p_curve.max(1.0);
            worst_rel = worst_rel.max(rel);
            assert!(
                out.pressure_pa <= p_curve * 1.05 + 5.0,
                "p {:.0} Pa exceeds the orifice curve at booked Q {:.1} L/min ({p_curve:.0} Pa)",
                out.pressure_pa,
                q_booked * 6e4
            );
        }
    }
    // Stroke energy from the books over whole cycles (storage returns
    // at cycle boundaries): hand+bias work covers delivered+leak work.
    let churn = chamber.hand_work_j + chamber.bias_work_j;
    assert!(
        churn >= chamber.nozzle_work_j + chamber.leak_work_j - 0.05 * churn.abs() - 1e-9,
        "hand+bias work {churn:.2} J < delivered+leak {} J over the pumped cycles",
        chamber.nozzle_work_j + chamber.leak_work_j
    );
    println!("orifice-curve worst rel diff {worst_rel:.2e}, peak p {peak_p:.0} Pa");
    assert!(worst_rel < 0.02, "pressure tracks the nozzle curve");
    // Independent ceiling: the grip cap through A_eff bounds the pressure
    // (r/coeff = 1/A_eff by the virtual-work derivation in `wedge`).
    let bound = (0.5 * carry::STRENGTH) / geom.effective_area_m2() + 200.0;
    assert!(
        peak_p <= bound,
        "peak pressure {peak_p:.0} Pa above the grip-cap bound {bound:.0} Pa"
    );
    assert!(
        (500.0..=2500.0).contains(&peak_p),
        "peak hand pressure {peak_p:.0} Pa outside the researched 0.5-2.5 kPa"
    );
}
