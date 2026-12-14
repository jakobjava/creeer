//! G3.2 step 5 (research section 8 step 5, bands from 2.5/B.4): a reference
//! wedge chamber — L 0.75 m, W 0.35 m pointed boards, tip gap 20 cm, the
//! B.4 mid-case — pumped by a scripted hand, never by the chamber API: the
//! driver commands where the handle means to be and the grip spring (the
//! ADR-0036 law's numbers: stiffness `m w^2`, damping `2 m w` at 8 Hz, cap
//! the one-hand strength, `carry::STRENGTH`/2) does the rest. Delivered
//! litres are the nozzle's mole book converted at the stated air density
//! (ambient pressure, 293.15 K).
//!
//! Board stations are the measured outline of the pointed reference board
//! (width growing linearly from the hinge point to W at the tip, the plan
//! shape behind B.4's `V = (1/3) W L h`).

use super::chamber::{Chamber, ChamberDrive, ChamberGeom, Station};
use crate::carry;
use crate::hearth::{Hearth, Port};
use crate::hearth_tests::build_hearth;
use creeer_materials::MaterialTable;
use creeer_materials::species::R;
use std::f64::consts::PI;

pub(crate) const DT: f64 = 1.0 / 60.0;
pub(crate) const T_AIR: f64 = 293.15;
pub(crate) const P_AMB: f64 = 101_325.0;
pub(crate) const LENGTH: f64 = 0.75;
pub(crate) const WIDTH: f64 = 0.35;
pub(crate) const GRIP_LEVER: f64 = 0.68;
pub(crate) const U_CLOSED: f64 = 0.02;
pub(crate) const U_OPEN: f64 = 0.20;
pub(crate) const NOZZLE_D: f64 = 0.020;
pub(crate) const INLET_D: f64 = 0.050;
/// Top board: pointed outline area x 25 mm spruce at 500 kg/m3 (1.64 kg).
pub(crate) const BOARD_MASS_KG: f64 = 0.5 * LENGTH * WIDTH * 0.025 * 500.0;

/// The leather row's seam conductance, read from the shipped data (the
/// chamber's leak rate is data, never a test constant).
pub(crate) fn seam_per_m() -> f64 {
    MaterialTable::reference()
        .get("leather")
        .expect("leather row")
        .membrane
        .expect("leather is a membrane skin")
        .seam_conductance_per_m
}

pub(crate) fn reference_geom() -> ChamberGeom {
    let stations: Vec<Station> = (0..5)
        .map(|i| {
            let s = LENGTH * i as f64 / 4.0;
            Station {
                along_m: s,
                width_m: WIDTH * s / LENGTH,
            }
        })
        .collect();
    ChamberGeom::wedge(
        stations,
        LENGTH,
        GRIP_LEVER,
        5e-4,
        Port {
            area_m2: PI * (NOZZLE_D / 2.0) * (NOZZLE_D / 2.0),
            discharge_coeff: 0.62,
        },
        Port {
            area_m2: PI * (INLET_D / 2.0) * (INLET_D / 2.0),
            discharge_coeff: 0.62,
        },
        seam_per_m(),
        T_AIR,
    )
}

/// The hand: where it means the tip gap to be, over one pumping cycle.
/// Each phase is a trapezoidal-velocity squeeze (ramp `RAMP` of the phase
/// at each end, steady travel between) — how a hand actually pumps, and
/// the flattest flow a single chamber can give the hearth; zero velocity
/// at the joins, as a hand that reverses there. Returns (target,
/// velocity).
pub(crate) const RAMP: f64 = 0.1;
pub(crate) fn hand_target(t: f64, cycle_s: f64, open_s: f64, u_open: f64) -> (f64, f64) {
    // (position fraction, velocity fraction per second) of one phase.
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
    let phase = t.rem_euclid(cycle_s);
    if phase < open_s {
        let (p, d) = seg(phase / open_s);
        (
            U_CLOSED + (u_open - U_CLOSED) * p,
            (u_open - U_CLOSED) * d / open_s,
        )
    } else {
        let (p, d) = seg((phase - open_s) / (cycle_s - open_s));
        (
            u_open + (U_CLOSED - u_open) * p,
            (U_CLOSED - u_open) * d / (cycle_s - open_s),
        )
    }
}

/// One hand pushing: the grip spring's numbers from ADR-0036's law
/// (`hands.rs`: `k = m w^2`, `c = 2 m w`, cap the strength — one hand here,
/// the other tends the fire), plus the top board's weight referred to the
/// tip-gap coordinate (its centre of mass sits at 2L/3 on a pointed board).
pub(crate) fn hand_drive(target: f64, target_v: f64) -> ChamberDrive {
    let w = 2.0 * PI * carry::GRIP_HZ;
    ChamberDrive {
        target_drive_m: target,
        target_velocity_m_s: target_v,
        grip_stiffness_n_per_m: BOARD_MASS_KG * w * w,
        grip_damping_n_s_per_m: 2.0 * BOARD_MASS_KG * w,
        grip_force_cap_n: 0.5 * carry::STRENGTH,
        bias_n: -BOARD_MASS_KG * 9.806_65 * (2.0 / 3.0),
        downstream_gauge_pa: 0.0,
        ambient_pressure_pa: P_AMB,
    }
}

/// Litres of nozzle delivery from a mole delta at the stated conditions.
pub(crate) fn litres(mol: f64) -> f64 {
    mol * R * T_AIR / P_AMB * 1e3
}

/// Pumps `cycles` hand strokes into `chamber`, returning per-stroke
/// delivered litres (nozzle book over each closing phase) and the
/// chamber's peak gauge pressure.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn pump_strokes(
    chamber: &mut Chamber,
    cycles: f64,
    cycle_s: f64,
    open_s: f64,
    u_open: f64,
) -> (Vec<f64>, f64) {
    let steps = (cycles * cycle_s / DT).round() as usize;
    let mut delivered = Vec::new();
    let mut at_close_start = chamber.nozzle_out_mol;
    let mut peak_p = 0.0f64;
    let mut prev_phase = 0.0f64;
    for i in 0..steps {
        let t = i as f64 * DT;
        let phase = t.rem_euclid(cycle_s);
        if prev_phase < open_s && phase >= open_s {
            // Opening just ended: the closing stroke starts here.
            at_close_start = chamber.nozzle_out_mol;
        }
        if phase < prev_phase && i > 0 {
            // The cycle wrapped: the stroke just pumped is booked.
            delivered.push(litres(chamber.nozzle_out_mol - at_close_start));
        }
        prev_phase = phase;
        let (target, vel) = hand_target(t, cycle_s, open_s, u_open);
        let out = chamber.step(DT, &hand_drive(target, vel));
        peak_p = peak_p.max(out.pressure_pa);
    }
    delivered.push(litres(chamber.nozzle_out_mol - at_close_start));
    (delivered, peak_p)
}

#[test]
fn the_reference_build_delivers_five_to_eighteen_litres_a_stroke() {
    let geom = reference_geom();
    // B.4's wedge: Vmax = (1/3) W L h = 17.5 L at a 20 cm tip gap.
    let vmax = geom.volume_m3(U_OPEN) - geom.dead_volume_m3;
    assert!(
        (vmax / 0.0175 - 1.0).abs() < 0.01,
        "wedge volume at 20 cm gap {vmax:.4} m3"
    );
    let mut chamber = Chamber::new(geom, U_CLOSED, P_AMB);
    let (strokes, peak_p) = pump_strokes(&mut chamber, 5.0, 2.4, 0.8, U_OPEN);
    println!(
        "strokes (L): {} (peak gauge {peak_p:.0} Pa, hand work {:.1} J, nozzle work {:.1} J)",
        strokes
            .iter()
            .map(|l| format!("{l:.1}"))
            .collect::<Vec<_>>()
            .join(", "),
        chamber.hand_work_j,
        chamber.nozzle_work_j
    );
    assert_eq!(strokes.len(), 5, "one book per closing stroke");
    for (i, l) in strokes.iter().enumerate() {
        assert!(
            (5.0..=18.0).contains(l),
            "stroke {i} delivered {l:.1} L outside the researched 5-18 L band"
        );
    }
    let mean = strokes.iter().sum::<f64>() / strokes.len() as f64;
    assert!(
        (9.0..=16.0).contains(&mean),
        "mean delivery {mean:.1} L/stroke (reseached delivered share of B.4's wedge)"
    );
    // No energy created: over whole strokes the hand's booked work (plus
    // the board-weight bias book, which returns over a cycle) covers the
    // pressure work delivered and leaked, within the books' tolerance.
    let churn = chamber.hand_work_j + chamber.bias_work_j;
    assert!(
        churn >= chamber.nozzle_work_j + chamber.leak_work_j - 0.05 * churn.abs() - 1e-9,
        "hand+bias work {churn:.2} J < delivered+leak {} J",
        chamber.nozzle_work_j + chamber.leak_work_j
    );
    assert!(
        churn <= 1.8 * (chamber.nozzle_work_j + chamber.leak_work_j).abs() + 1.0,
        "hand work {churn:.2} J wildly above delivered+leak {} J",
        chamber.nozzle_work_j + chamber.leak_work_j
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

#[test]
#[allow(clippy::cast_possible_truncation)]
fn a_closed_nozzle_stalls_the_hand_at_its_force_cap() {
    let mut geom = reference_geom();
    geom.nozzle.area_m2 = 0.0;
    let mut chamber = Chamber::new(geom, U_CLOSED, P_AMB);
    let mut max_force = 0.0f64;
    let mut min_u_during_close = U_OPEN;
    // Prime open, then push shut three times against the sealed nozzle.
    let steps = (3.0 * 2.4 / DT).round() as usize;
    for i in 0..steps {
        let t = i as f64 * DT;
        let (target, vel) = hand_target(t, 2.4, 0.8, U_OPEN);
        let out = chamber.step(DT, &hand_drive(target, vel));
        max_force = max_force.max(out.grip_force_n.abs());
        if t.rem_euclid(2.4) >= 0.8 {
            min_u_during_close = min_u_during_close.min(out.drive_m);
        }
    }
    println!(
        "closed: delivered {:.3} L, closest approach to shut {:.3} m (commanded {:.2}), \
         peak grip {max_force:.0} N (cap {:.0}), hand work {:.2} J, nozzle work {:.2} J, leak work {:.2} J",
        litres(chamber.nozzle_out_mol),
        min_u_during_close,
        U_CLOSED,
        0.5 * carry::STRENGTH,
        chamber.hand_work_j,
        chamber.nozzle_work_j,
        chamber.leak_work_j
    );
    assert!(
        chamber.nozzle_out_mol.abs() < 1e-12,
        "a sealed nozzle delivers nothing"
    );
    assert!(
        min_u_during_close > U_OPEN - 0.035,
        "the board pushed shut only {:.3} m of its {:.2} m stroke before stalling",
        U_OPEN - min_u_during_close,
        U_OPEN - U_CLOSED
    );
    assert!(
        max_force >= 0.95 * 0.5 * carry::STRENGTH,
        "the grip reached its cap ({max_force:.0} N) and stalled there"
    );
    // Zero creation, booked: nothing delivered, leak work is covered by
    // the hand+bias work booked in (the stall's small elastic travel).
    assert!(
        chamber.nozzle_work_j + chamber.leak_work_j
            <= chamber.hand_work_j + chamber.bias_work_j + 0.02 + 1e-9,
        "delivered+leak work {} J exceeds booked hand+bias {} J",
        chamber.nozzle_work_j + chamber.leak_work_j,
        chamber.hand_work_j + chamber.bias_work_j
    );
}

#[test]
#[allow(clippy::cast_possible_truncation)]
fn sustained_pumping_at_300_litres_a_minute_heats_the_forge() {
    // Step 3's hearth rig, fed by the chamber instead of a stated flow:
    // a steady squeeze at 26 strokes/min (inside the researched 20-30),
    // opening for the first fifth of each cycle, full 20 cm tip opening —
    // mean delivery lands at the sustained ~300 L/min the step-3 curve
    // peaks on. (Sweep measured in development: steady flow quenches this
    // rig between 450 and 500 L/min; the pulsed plateau here stays under
    // that, which is what lets a real single chamber light the bed.)
    let mut hearth: Hearth = build_hearth(20);
    let mut chamber = Chamber::new(reference_geom(), U_CLOSED, P_AMB);
    let (cycle_s, open_s, u_open) = (2.28, 0.456, U_OPEN);
    let duration_s = 600.0;
    let window_steps = (0.1 / DT).round() as usize;
    let mut peak_bed = hearth.bed_temperature_k();
    let mut window_mol = 0.0f64;
    let mut window_idx = 0usize;
    let mol_per_m3 = P_AMB / (R * T_AIR);
    let total_steps = (duration_s / DT).round() as usize;
    for i in 0..total_steps {
        let t = i as f64 * DT;
        let (target, vel) = hand_target(t, cycle_s, open_s, u_open);
        let before = chamber.nozzle_out_mol;
        chamber.step(DT, &hand_drive(target, vel));
        window_mol += (chamber.nozzle_out_mol - before) / mol_per_m3;
        window_idx += 1;
        if window_idx == window_steps {
            let q_mean = window_mol / 0.1;
            let out = hearth.step(0.1, q_mean.max(0.0));
            peak_bed = peak_bed.max(out.bed_temperature_k);
            window_mol = 0.0;
            window_idx = 0;
        }
    }
    let mean_l_min = litres(chamber.nozzle_out_mol) / duration_s * 60.0;
    println!(
        "mean delivery {mean_l_min:.0} L/min, peak bed {:.0} C",
        peak_bed - 273.15
    );
    assert!(
        (260.0..=340.0).contains(&mean_l_min),
        "chamber mean delivery {mean_l_min:.0} L/min is not the sustained ~300"
    );
    assert!(
        peak_bed - 273.15 >= 1100.0,
        "forge bed peaked at {:.0} C, below the researched 1100 C at 300 L/min",
        peak_bed - 273.15
    );
    assert!(
        peak_bed - 273.15 <= 1350.0,
        "forge bed peaked at {:.0} C, above the researched 1350 C band",
        peak_bed - 273.15
    );
    // Stop pumping: the bed sags as the blast dies (research 2.5).
    let at_stop = hearth.bed_temperature_k();
    for _ in 0..1800 {
        hearth.step(0.1, 0.0);
    }
    let sagged = hearth.bed_temperature_k();
    println!(
        "bed at stop {:.0} C, after 180 s unpumped {:.0} C",
        at_stop - 273.15,
        sagged - 273.15
    );
    assert!(
        at_stop - sagged >= 100.0,
        "bed sagged only {:.0} K in 180 s without pumping",
        at_stop - sagged
    );
}
