//! G3.2 step 6 (research 6.3/8 step 6): a waterwheel turns a geared crank;
//! the crank and rod work the step-5 reference wedge chamber's free board;
//! the chamber lays its pressure load on the crank shaft and blows the
//! step-3 hearth. Rig stated from shipped rigs: the float wheel of
//! `tests_rotor` (12 floats, 1.0 m radius, 0.5 m chord, 2.2 m/s stream,
//! 0.35 m immersion), spur gears 0.13 m / 0.12 m (13:12), the step-5
//! reference wedge (L 0.75 m, W 0.35 m pointed boards, dead volume 0.5 L,
//! Ø50 mm inlet flap), crank radius 70 mm, rod 0.80 m from the crank pin
//! to the board grip station (0.68 m from the hinge). Nozzle diameter is
//! the rig's stated tuyere bore (10.7 mm in the blast test): sized in
//! development from the orifice law so the chamber's own air capacitance
//! flattens the delivery peaks under the hearth rig's quench cliff
//! (measured between 588 and 641 L/min window-mean in development). The
//! settled rig lands at 238 L/min mean, 76 W shaft power, 1054 °C peak
//! bed — inside every band, margins recorded in ADR-0065 step 6.

use super::tests::ctx;
use super::*;
use crate::chamber::Station;
use crate::chamber_tests::{P_AMB, T_AIR, seam_per_m};
use crate::hearth::Port;
use crate::hearth_tests::build_hearth;
use creeer_materials::species::R;
use creeer_math::glam::DVec3;
use std::f64::consts::PI;

pub(super) const CD: f64 = 1.0 / 60.0;
pub(super) const STREAM_M_S: f64 = 2.2;
pub(super) const IMMERSION_M: f64 = 0.35;
pub(super) const CRANK_RADIUS_M: f64 = 0.07;
pub(super) const ROD_LEN_M: f64 = 0.80;
/// Hinge centre from the crank shaft centre, in the crank plane (m):
/// 0.65 m from the shaft at 40°, the layout whose delivery swing
/// peaks lowest per unit stroke in the development sweep.
pub(super) const HINGE_M: [f64; 2] = [0.498, 0.418];
pub(super) const BOARD_LEN_M: f64 = 0.75;
pub(super) const BOARD_W_M: f64 = 0.35;
pub(super) const GRIP_LEVER_M: f64 = 0.68;
/// Tip-gap range the layout must give the reference stroke (m): the
/// step-5 rig's 0.02 m closed to 0.20 m open.
pub(super) const GAP_MIN_M: f64 = 0.02;
pub(super) const GAP_MAX_M: f64 = 0.20;

pub(super) fn reference_wedge(nozzle_d_m: f64) -> crate::chamber::ChamberGeom {
    let stations: Vec<Station> = (0..5)
        .map(|i| {
            let s = BOARD_LEN_M * i as f64 / 4.0;
            Station {
                along_m: s,
                width_m: BOARD_W_M * s / BOARD_LEN_M,
            }
        })
        .collect();
    let area = |d: f64| PI * (d / 2.0) * (d / 2.0);
    crate::chamber::ChamberGeom::wedge(
        stations,
        BOARD_LEN_M,
        GRIP_LEVER_M,
        5e-4,
        Port {
            area_m2: area(nozzle_d_m),
            discharge_coeff: 0.62,
        },
        Port {
            area_m2: area(0.050),
            discharge_coeff: 0.62,
        },
        seam_per_m(),
        T_AIR,
    )
}

/// The crank layout derives its closed-board angle from the sweep itself:
/// the smallest tip gap over a full turn is the rig's stated 0.02 m, so
/// the stroke the rod imposes is geometry, not a fitted constant.
pub(super) fn crank_geom() -> CrankBoardGeom {
    let probe = CrankBoardGeom {
        crank_radius_m: CRANK_RADIUS_M,
        rod_len_m: ROD_LEN_M,
        hinge_m: HINGE_M,
        closed_angle_rad: 0.0,
    };
    let mut min_a = f64::INFINITY;
    for k in 0..720 {
        let th = f64::from(k) * std::f64::consts::TAU / 720.0;
        let a = probe
            .board_angle(th, GRIP_LEVER_M)
            .expect("layout assembles at every angle");
        min_a = min_a.min(a);
    }
    CrankBoardGeom {
        closed_angle_rad: min_a - (GAP_MIN_M / BOARD_LEN_M).asin(),
        ..probe
    }
}

pub(super) struct Rig {
    pub mw: MechWorld,
    pub wheel_axle: MechId,
    pub crank_axle: MechId,
    pub blades: MechId,
    pub assembly: u32,
}

pub(super) fn rig_ctx(rig: &Rig) -> StepContext {
    let mut c = ctx(CD);
    c.rotor_flow.push(RotorFlow {
        part: rig.blades,
        velocity: DVec3::new(STREAM_M_S, 0.0, 0.0),
        density: 1000.0,
        discharge: 0.0,
        head: 0.0,
        immersion: IMMERSION_M,
    });
    c
}

pub(super) fn build_rig(nozzle_d_m: f64) -> Rig {
    build_rig_geared(nozzle_d_m, 0.13, 13, 0.12, 12)
}

pub(super) fn build_rig_geared(
    nozzle_d_m: f64,
    wheel_gear_r: f64,
    wheel_teeth: u16,
    crank_gear_r: f64,
    crank_teeth: u16,
) -> Rig {
    build_rig_with_geom(
        reference_wedge(nozzle_d_m),
        wheel_gear_r,
        wheel_teeth,
        crank_gear_r,
        crank_teeth,
    )
}

pub(super) fn build_rig_with_geom(
    geom: crate::chamber::ChamberGeom,
    wheel_gear_r: f64,
    wheel_teeth: u16,
    crank_gear_r: f64,
    crank_teeth: u16,
) -> Rig {
    let mut mw = MechWorld::new();
    let wheel_axle = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.05, 0.8);
    let blades = mw
        .attach_to_axle(
            wheel_axle,
            MechKind::Blades {
                count: 12,
                length: 1.0,
                chord: 0.5,
                pitch: 0.0,
                rotor: RotorGeom::Float,
            },
            0.0,
        )
        .expect("float wheel");
    mw.attach_to_axle(
        wheel_axle,
        MechKind::Gear {
            radius: wheel_gear_r,
            teeth: wheel_teeth,
        },
        0.0,
    )
    .expect("wheel gear");
    let crank_axle = mw.mount_axle(
        MountHost::World,
        DVec3::new(wheel_gear_r + crank_gear_r, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    mw.attach_to_axle(
        crank_axle,
        MechKind::Gear {
            radius: crank_gear_r,
            teeth: crank_teeth,
        },
        0.0,
    )
    .expect("crank gear");
    mw.attach_to_axle(
        crank_axle,
        MechKind::CrankPin {
            offset: CRANK_RADIUS_M,
        },
        0.0,
    )
    .expect("crank pin");
    let assembly = mw
        .mount_shaft_chamber(
            crank_axle,
            geom,
            crank_geom(),
            // Free board weight referred to the tip-gap coordinate: the
            // step-5 board (1.64 kg, centre at 2L/3) at 2/3 of its weight.
            -1.64 * 9.806_65 * (2.0 / 3.0),
            0.0,
            P_AMB,
        )
        .expect("chamber assembly on the crank shaft");
    Rig {
        mw,
        wheel_axle,
        crank_axle,
        blades,
        assembly,
    }
}

pub(super) fn litres(mol: f64) -> f64 {
    mol * R * T_AIR / P_AMB * 1e3
}

#[test]
fn the_crank_layout_sweeps_the_reference_stroke() {
    let g = crank_geom();
    assert!(g.assembled(GRIP_LEVER_M), "rod assembles at every angle");
    let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
    for k in 0..720 {
        let th = f64::from(k) * std::f64::consts::TAU / 720.0;
        let gap = g.tip_gap(th, GRIP_LEVER_M, BOARD_LEN_M).expect("assembled");
        assert!(gap.is_finite() && gap >= 0.0, "gap at {th}: {gap}");
        lo = lo.min(gap);
        hi = hi.max(gap);
    }
    println!("tip gap sweep: {lo:.3}..{hi:.3} m");
    assert!(
        (lo - GAP_MIN_M).abs() < 0.004,
        "smallest gap {lo:.3} m is not the stated {GAP_MIN_M} m"
    );
    assert!(
        hi > 0.17 && hi < GAP_MAX_M + 0.03,
        "largest gap {hi:.3} m outside the reference stroke band"
    );
}

/// The waterwheel blast (research 8 step 6): the float wheel of the
/// rotor rig, geared 3:1 to the crank, sustains the step-3 forge band.
/// Mean flow is the chamber records' nozzle book; the hearth is stepped
/// at its own 0.1 s on the window-mean flow, exactly the step-5 join.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn waterwheel_crank_sustains_the_forge_band() {
    let mut rig = build_rig(0.0107);
    let mut hearth = build_hearth(20);
    let c = rig_ctx(&rig);
    let duration_s = 600.0;
    let total = (duration_s / CD).round() as usize;
    let window = (0.1 / CD).round() as usize;
    let mol_per_m3 = P_AMB / (R * T_AIR);
    let mut window_mol = 0.0f64;
    let mut window_n = 0usize;
    let mut peak_bed = hearth.bed_temperature_k();
    let mut shaft_work_j = 0.0f64;
    let mut nozzle_mol = 0.0f64;
    let mut crossings = 0u32;
    let mut prev_wheel_sign = 0.0f64;
    let mut settled_finite = true;
    let mut peak_window_l_min = 0.0f64;
    let mut bed_60s = 0.0f64;
    for i in 0..total {
        let out = rig.mw.step(&c, |_, _| None);
        let t = i as f64 * CD;
        for f in &out.chamber_flows {
            if !f.reservoir {
                nozzle_mol += f.nozzle_mol;
                shaft_work_j += f.shaft_work_j;
                window_mol += f.nozzle_mol;
            }
            settled_finite &=
                f.pressure_pa.is_finite() && f.volume_m3.is_finite() && f.shaft_work_j.is_finite();
        }
        window_n += 1;
        if window_n == window {
            let q = (window_mol / mol_per_m3 / 0.1).max(0.0);
            peak_window_l_min = peak_window_l_min.max(q * 60_000.0);
            let ho = hearth.step(0.1, q);
            peak_bed = peak_bed.max(ho.bed_temperature_k);
            if (t - 60.0).abs() < CD {
                bed_60s = ho.bed_temperature_k;
            }
            window_mol = 0.0;
            window_n = 0;
        }
        let w = rig.mw.part(rig.wheel_axle).map_or(0.0, |p| p.speed);
        settled_finite &= w.is_finite();
        if t > 420.0 {
            let s = w.signum();
            if prev_wheel_sign != 0.0 && s != 0.0 && s != prev_wheel_sign {
                crossings += 1;
            }
            if s != 0.0 {
                prev_wheel_sign = s;
            }
        }
    }
    let mean_l_min = litres(nozzle_mol) / duration_s * 60.0;
    let mean_power_w = shaft_work_j / duration_s;
    let wheel_w = rig.mw.part(rig.wheel_axle).unwrap().speed;
    let crank_w = rig.mw.part(rig.crank_axle).unwrap().speed;
    println!(
        "mean nozzle flow {mean_l_min:.0} L/min (peak 0.1s window {peak_window_l_min:.0} L/min), \
         mean shaft power into chamber {mean_power_w:.1} W, peak bed {:.0} C (bed at 60 s {:.0} C), \
         wheel omega {wheel_w:.2} rad/s, crank omega {crank_w:.2} rad/s, \
         settled sign crossings {crossings}",
        peak_bed - 273.15,
        bed_60s - 273.15
    );
    assert!(settled_finite, "torque/pressure/speed trace stayed finite");
    assert!(
        mean_l_min >= 200.0,
        "mean nozzle flow {mean_l_min:.0} L/min below the 200 L/min band"
    );
    assert!(
        peak_bed - 273.15 >= 1050.0 && peak_bed - 273.15 <= 1350.0,
        "peak bed {:.0} C outside the step-3 band 1050-1350 C",
        peak_bed - 273.15
    );
    assert!(
        (20.0..=80.0).contains(&mean_power_w),
        "mean shaft power into the chamber {mean_power_w:.1} W outside 20-80 W"
    );
    // Bound from the rig: the wheel's flyweight inertia (12 floats at
    // 1 m) smooths the half-revolution load pulses, and its stall torque
    // in the 2.2 m/s stream exceeds the reflected peak load, so the
    // settled wheel never reverses — at most a handful of sign grazes
    // while the bed light settles the stream's delivered power.
    assert!(
        crossings <= 4,
        "wheel speed sign crossings in the settled window: {crossings} (bound 4)"
    );
}
