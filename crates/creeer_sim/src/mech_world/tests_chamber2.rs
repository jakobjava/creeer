//! Step-6 rigs, second file: the jammed-nozzle stall ledger, the
//! reservoir ripple, and the per-step cost. Shared rig in
//! `tests_chamber`; bands from the brief (research 8 step 6).

use super::tests::ctx;
use super::tests_chamber::{CD, litres, rig_ctx, build_rig};
use super::*;
use crate::chamber::ChamberGeom;
use crate::chamber_tests::{P_AMB, T_AIR, seam_per_m};
use crate::hearth::Port;
use creeer_math::glam::DVec3;
use creeer_materials::species::R;
use std::f64::consts::PI;
use std::time::Instant;

fn disc_area(d_m: f64) -> f64 {
    PI * (d_m / 2.0) * (d_m / 2.0)
}

/// Jammed tuyere (research 6.3: a jammed chamber stalls the wheel):
/// nozzle bore closed, the crank keeps forcing the volume down curve,
/// pressure climbs the isothermal book, and the load torque must stall
/// the drive on seam-leak creep alone — no NaN, no energy invented.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn jammed_nozzle_stalls_the_wheel_on_leak_creep() {
    let mut rig = build_rig(0.0);
    let c = rig_ctx(&rig);
    let duration_s = 180.0;
    let total = (duration_s / CD).round() as usize;
    let settle_from = duration_s - 20.0;
    let mut shaft_j = 0.0f64;
    let mut rhs_j = 0.0f64;
    let mut nozzle_mol = 0.0f64;
    let mut finite = true;
    let mut settle_max_wheel = 0.0f64;
    let mut settle_max_crank = 0.0f64;
    let mut leak_creep_mol = 0.0f64;
    for i in 0..total {
        let out = rig.mw.step(&c, |_, _| None);
        let t = i as f64 * CD;
        for f in &out.chamber_flows {
            if f.reservoir {
                continue;
            }
            finite &= f.pressure_pa.is_finite()
                && f.volume_m3.is_finite()
                && f.shaft_work_j.is_finite()
                && f.stored_work_j.is_finite();
            nozzle_mol += f.nozzle_mol;
            shaft_j += f.shaft_work_j;
            rhs_j += f.nozzle_work_j
                + f.leak_work_j
                + f.intake_work_j
                + f.stored_work_j
                + f.bias_work_j;
            if t >= settle_from {
                leak_creep_mol += f.leak_mol;
            }
        }
        let w = rig.mw.part(rig.wheel_axle).map_or(0.0, |p| p.speed);
        let k = rig.mw.part(rig.crank_axle).map_or(0.0, |p| p.speed);
        finite &= w.is_finite() && k.is_finite();
        if t >= settle_from {
            settle_max_wheel = settle_max_wheel.max(w.abs());
            settle_max_crank = settle_max_crank.max(k.abs());
        }
    }
    let ledger_rel = (shaft_j - rhs_j).abs() / shaft_j.abs().max(1.0);
    println!(
        "jammed: settled max |wheel omega| {settle_max_wheel:.4} rad/s, \
         crank {settle_max_crank:.4} rad/s, shaft work {shaft_j:.2} J, \
         flow+leak+stored+bias book {rhs_j:.2} J, ledger rel {ledger_rel:.2e}, \
         settled leak creep {:.3} mol, nozzle book {nozzle_mol:.2e} mol",
        litres(leak_creep_mol)
    );
    assert!(finite, "jammed run stayed finite throughout");
    assert!(
        settle_max_wheel < 0.05 && settle_max_crank < 0.15,
        "drive did not stall: wheel {settle_max_wheel} crank {settle_max_crank} rad/s"
    );
    assert!(
        nozzle_mol.abs() < 1e-9,
        "a sealed nozzle booked {nozzle_mol} mol"
    );
    // The ledger, per run (brief tolerance 1e-6 relative): shaft work
    // booked in never exceeds flow work + leak work + intake work +
    // stored air work + bias work — and closes to that tolerance, so
    // nothing is invented on either side.
    let tol = 1e-6 * shaft_j.abs().max(1.0);
    assert!(
        shaft_j <= rhs_j + tol,
        "shaft work {shaft_j:.4} J exceeds delivered books {rhs_j:.4} J by more than 1e-6 relative"
    );
    assert!(
        shaft_j + tol >= rhs_j,
        "shaft work {shaft_j:.4} J falls short of delivered books {rhs_j:.4} J by more than 1e-6 relative"
    );
}

/// Reservoir sizing stated from the orifice law at the weighted-board
/// pressure: a Ø15 mm tuyere passes the single chamber's settled mean
/// (~250 L/min) at ≈900 Pa; the weighted piston (8.3 kg over a
/// 0.09 m² bore) holds that pressure while its travel absorbs the
/// stroke pulses. Bias is the piston-plus-load weight in the drive
/// coordinate (piston: dy/du = 1 exactly).
fn reservoir_geom() -> (ChamberGeom, f64) {
    const BORE_AREA_M2: f64 = 0.09;
    const P_RES_PA: f64 = 900.0;
    let mass_kg = P_RES_PA * BORE_AREA_M2 / 9.806_65;
    (
        ChamberGeom::piston(
            BORE_AREA_M2,
            2e-3,
            Port {
                area_m2: disc_area(0.015),
                discharge_coeff: 0.62,
            },
            Port {
                area_m2: disc_area(0.050),
                discharge_coeff: 0.62,
            },
            seam_per_m() * 1.6,
            T_AIR,
        ),
        -mass_kg * 9.806_65,
    )
}

#[allow(clippy::cast_possible_truncation)]
fn run_series(with_reservoir: bool, duration_s: f64) -> (Vec<f64>, f64, f64, f64) {
    let mut rig = build_rig(0.016);
    if with_reservoir {
        let (geom, bias_n) = reservoir_geom();
        assert!(
            rig.mw.add_reservoir(rig.assembly, geom, bias_n, 0.20),
            "reservoir assembly accepted"
        );
    }
    let c = rig_ctx(&rig);
    let mol_per_m3 = P_AMB / (R * T_AIR);
    let window_from = duration_s - 60.0;
    let total = (duration_s / CD).round() as usize;
    let mut series: Vec<f64> = Vec::new();
    let (mut lo_u, mut hi_u) = (f64::INFINITY, 0.0f64);
    for i in 0..total {
        let out = rig.mw.step(&c, |_, _| None);
        let t = i as f64 * CD;
        for f in &out.chamber_flows {
            let take = if with_reservoir { f.reservoir } else { !f.reservoir };
            if take && t >= window_from {
                series.push(f.nozzle_mol / mol_per_m3 / CD);
            }
            if f.reservoir {
                lo_u = lo_u.min(f.drive_m);
                hi_u = hi_u.max(f.drive_m);
            }
        }
    }
    let n = series.len() as f64;
    let mean = series.iter().sum::<f64>() / n;
    let var = series.iter().map(|q| (q - mean) * (q - mean)).sum::<f64>() / n;
    (series, mean, var.sqrt(), hi_u - lo_u)
}

#[test]
fn reservoir_at_least_halves_the_blast_ripple() {
    let (_s1, mean1, std1, _) = run_series(false, 300.0);
    let (_s2, mean2, std2, travel) = run_series(true, 300.0);
    let l_min = |q: f64| q * 60_000.0;
    println!(
        "single: mean {:.0} L/min stddev {:.0} L/min; reservoir: mean {:.0} L/min \
         stddev {:.0} L/min; reservoir piston travel used {travel:.3} m",
        l_min(mean1),
        l_min(std1),
        l_min(mean2),
        l_min(std2)
    );
    assert!(
        (mean2 / mean1 - 1.0).abs() <= 0.10,
        "means differ by more than 10%: {mean1} vs {mean2} m3/s"
    );
    assert!(
        std2 <= 0.5 * std1,
        "reservoir stddev {std2} m3/s does not halve the single-chamber {std1} m3/s"
    );
    assert!(
        travel > 0.005 && travel < 0.39,
        "reservoir piston travel {travel:.3} m leaves the stated 0..0.40 m stroke"
    );
}

/// Per-step cost (LAWS 11): worst batch of stated reps, chamber rig
/// against the same wheel without a chamber, release timings.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn chamber_step_cost_inside_the_tick_budget() {
    fn worst_batch_per_step<F: FnMut()>(reps: usize, steps: usize, mut f: F) -> f64 {
        let mut worst = 0.0f64;
        for _ in 0..reps {
            let t0 = Instant::now();
            for _ in 0..steps {
                f();
            }
            worst = worst.max(t0.elapsed().as_secs_f64() / steps as f64);
        }
        worst * 1e3
    }
    let mut rig = build_rig(0.016);
    let c = rig_ctx(&rig);
    for _ in 0..120 {
        rig.mw.step(&c, |_, _| None);
    }
    let with_ms = worst_batch_per_step(5, 200, || {
        rig.mw.step(&c, |_, _| None);
    });
    // Same wheel and gears, no chamber assembly.
    let mut plain = MechWorld::new();
    let wa = plain.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.05, 0.8);
    let bl = plain
        .attach_to_axle(
            wa,
            MechKind::Blades {
                count: 12,
                length: 1.0,
                chord: 0.5,
                pitch: 0.0,
                rotor: RotorGeom::Float,
            },
            0.0,
        )
        .unwrap();
    plain
        .attach_to_axle(
            wa,
            MechKind::Gear {
                radius: 0.45,
                teeth: 36,
            },
            0.0,
        )
        .unwrap();
    let ca = plain.mount_axle(
        MountHost::World,
        DVec3::new(0.60, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    plain
        .attach_to_axle(
            ca,
            MechKind::Gear {
                radius: 0.15,
                teeth: 12,
            },
            0.0,
        )
        .unwrap();
    let mut pc = ctx(CD);
    pc.rotor_flow.push(RotorFlow {
        part: bl,
        velocity: DVec3::new(2.2, 0.0, 0.0),
        density: 1000.0,
        discharge: 0.0,
        head: 0.0,
        immersion: 0.35,
    });
    for _ in 0..120 {
        plain.step(&pc, |_, _| None);
    }
    let plain_ms = worst_batch_per_step(5, 200, || {
        plain.step(&pc, |_, _| None);
    });
    println!(
        "worst batch per mech+chamber step {with_ms:.3} ms (plain mech step {plain_ms:.3} ms) \
         against the 5 ms worst-tick budget"
    );
    assert!(
        with_ms < 5.0,
        "mech+chamber step {with_ms:.3} ms exceeds the 5 ms worst-tick budget"
    );
}
