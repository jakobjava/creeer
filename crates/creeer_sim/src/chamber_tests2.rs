//! Chamber tests, part 2 (split for the 400-line limit): worn-bag leak,
//! the piston build on the same law, and the step cost.

use crate::chamber::{Chamber, ChamberGeom, MeasuredDrive};
use crate::chamber_tests::{
    DT, P_AMB, T_AIR, U_CLOSED, U_OPEN, hand_drive, hand_target, pump_strokes, reference_geom,
};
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
