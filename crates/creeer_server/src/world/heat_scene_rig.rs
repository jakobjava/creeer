//! The hand-chamber rig of the fire play scene (fix round 1, R5:
//! extracted so the step-5 numbers live in exactly one scene-owned
//! place, each with its source; the sim's own test rigs are untouched
//! — cross-crate promotion of test helpers is future-improvements).
//! Sources: step-5 reference build (`chamber_tests.rs` in creeer_sim,
//! research sections 2.5/B.4) and ADR-0036's grip law via
//! `creeer_sim::carry`. No physics numbers change in the move.

use creeer_sim::carry;
use creeer_sim::chamber::{ChamberDrive, ChamberGeom, Station};
use creeer_sim::hearth::Port;
use creeer_sim::items::kit::Densities;
use std::f64::consts::PI;

// Ambient air for the rig (step-3 stated air, owned by heat_scene).
use super::{AMBIENT_K, AMBIENT_PA};

// --- The hand chamber (step-5 reference build restated) ---
// Board outline, grip lever, closed/open tip gaps, dead volume and
// nozzle/inlet ports below are the B.4 mid-case reference build
// (research 2.5: L 0.75 m, W 0.35 m pointed boards, 20 cm tip gap,
// O20 mm nozzle Cd 0.62, O50 mm inlet), as stated in step 5's rig.
pub(super) const CH_L: f64 = 0.75;
pub(super) const CH_W: f64 = 0.35;
pub(super) const CH_GRIP: f64 = 0.68;
pub(super) const CH_CLOSED: f64 = 0.02;
pub(super) const CH_OPEN: f64 = 0.20;
/// One pumping cycle (s) and its opening phase (s): 26 strokes/min,
/// step 5's sustained-pumping rig (research 2.5: 20-30 strokes/min).
pub(super) const CYCLE_S: f64 = 2.28;
pub(super) const OPEN_S: f64 = 0.456;
/// Top board mass (kg): pointed outline x 25 mm spruce at 500 kg/m3.
pub(super) const BOARD_KG: f64 = 0.5 * CH_L * CH_W * 0.025 * 500.0;

pub(super) fn chamber_geom(d: &Densities) -> ChamberGeom {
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
pub(super) fn hand_target(t: f64) -> (f64, f64) {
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
pub(super) fn hand_drive(target: f64, velocity: f64) -> ChamberDrive {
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
