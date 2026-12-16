//! A generic variable-volume chamber (G3.2 step 5, research sections 6.1-6.2):
//! air is swept by matter changing the volume between built parts — two
//! boards hinged at a nozzle with a skin bag between them, a piston in a
//! cylinder, any build whose volume is a known function of one drive
//! coordinate. No chamber kind exists: the geometry is measured from the
//! built solids (board outline stations, bore port, seam length) and every
//! rate comes from a port or a material row. Pressure is never minted: it
//! falls out of the drive's force balance against the flows the volume
//! change demands, capped by the drive's force cap (the hands' strength,
//! ADR-0036, when hands drive; a shaft's torque enters through the same
//! balance in step 6).
//!
//! Units: m, m3, Pa (gauge unless stated), mol, J, s, N. The chamber air
//! sits at the stated temperature (a bag at ambient); mole books use the
//! ideal gas at ambient pressure, exact to the gauge's few-per-mille.

use crate::hearth::Port;
use creeer_materials::species::R;

/// Molar mass of dry air (kg/mol), the standard composition value.
const M_AIR: f64 = 0.028_965;

/// One measured board station: distance along the board from the hinge
/// (m) and the board's width there (m), read off the built solid's outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub along_m: f64,
    pub width_m: f64,
}

/// Measured chamber geometry. Construct through [`ChamberGeom::wedge`] or
/// [`ChamberGeom::piston`], which derive the coefficients below from the
/// stations; nothing here is a per-build fitted constant.
#[derive(Clone, Debug, PartialEq)]
pub struct ChamberGeom {
    /// Board outline stations (wedge builds; empty for a piston).
    pub stations: Vec<Station>,
    /// Hinge to board tip along the board (m; piston: bore length, unused).
    pub board_length_m: f64,
    /// Hinge to the grip point along the board (m; piston: the drive ratio
    /// is 1, stored here as the bore area's lever of 1).
    pub grip_lever_m: f64,
    /// Volume that never sweeps (m3): the bag's dead volume at full close.
    pub dead_volume_m3: f64,
    /// The nozzle/tuyere port (a hollow piece's bore, research 6.1).
    pub nozzle: Port,
    /// The inlet flap port: one-way inward by pressure sign (see `step`).
    pub inlet: Port,
    /// Seam leak conductance (m3/(s Pa)): the bag skin row's per-metre
    /// conductance times the measured seam length.
    pub leak_conductance_m3_s_pa: f64,
    /// Chamber air temperature (K).
    pub air_temperature_k: f64,
    /// dV/d(drive) (m2): wedge tip-gap coefficient, piston bore area.
    volume_per_drive_m2: f64,
    /// Effective pressure area at the grip (m2): the pressure resultant's
    /// moment about the hinge divided by the grip lever (derivation in
    /// `wedge`), so `p = F_grip / A_eff` at the grip point.
    effective_area_m2: f64,
    /// Grip-point travel per unit drive travel (wedge: lever/tip; piston: 1).
    drive_ratio: f64,
    /// Board area from the stations (m2).
    board_area_m2: f64,
    /// Bag seam length from the board outline (m).
    seam_length_m: f64,
}

impl ChamberGeom {
    /// A wedge chamber from board outline stations (at most 5, the
    /// research's sampling), the board length and grip lever from the
    /// hinge, and the bag row's seam conductance per metre (m3/(s Pa m)).
    ///
    /// Derivations (uniform chamber pressure `p`, quasi-static, air
    /// inertia negligible at these flows — research 2.5): with outline
    /// width `w(s)` at distance `s` from the hinge, the pressure resultant
    /// on the free board is `p * ∫w ds` acting at the centroid, its moment
    /// about the hinge `p * ∫s w ds`, and a hand force at the grip lever
    /// `s_g` balances it at `F = p * (∫s w ds) / s_g`, hence
    /// `A_eff = (∫s w ds) / s_g`. The wedge gap grows linearly from the
    /// hinge, so the volume integral gives `V = h_tip * (∫s w ds) / L`
    /// (L = board length): the volume coefficient is the same moment over
    /// the tip station, and virtual work then agrees (`F dh_grip = p dV`
    /// exactly, no fitted factor — the research's "~0.6 of board area"
    /// is this ratio for a grip near `0.83 L` on a pointed board).
    #[allow(clippy::too_many_arguments)]
    pub fn wedge(
        stations: Vec<Station>,
        board_length_m: f64,
        grip_lever_m: f64,
        dead_volume_m3: f64,
        nozzle: Port,
        inlet: Port,
        seam_conductance_per_m: f64,
        air_temperature_k: f64,
    ) -> Self {
        assert!(
            stations.len() >= 2
                && stations.len() <= 5
                && board_length_m > 0.0
                && grip_lever_m > 0.0
                && grip_lever_m <= 2.0 * board_length_m
                && dead_volume_m3 >= 0.0
                && seam_conductance_per_m >= 0.0
                && air_temperature_k > 0.0
                && stations.windows(2).all(|w| w[1].along_m > w[0].along_m)
                && stations
                    .iter()
                    .all(|s| s.width_m >= 0.0 && s.along_m >= 0.0)
                && stations.last().is_some_and(|s| s.along_m <= board_length_m),
            "a wedge chamber needs 2-5 rising stations on its board"
        );
        // Exact integrals of the piecewise-linear outline.
        let (mut area, mut moment, mut seam) = (0.0, 0.0, stations[0].width_m);
        for w in stations.windows(2) {
            let (s0, s1) = (w[0].along_m, w[1].along_m);
            let (w0, w1) = (w[0].width_m, w[1].width_m);
            let d = s1 - s0;
            area += 0.5 * (w0 + w1) * d;
            moment += d * (s0 * (2.0 * w0 + w1) + s1 * (w0 + 2.0 * w1)) / 6.0;
            seam += 2.0 * (d * d + (0.5 * (w1 - w0)) * (0.5 * (w1 - w0))).sqrt();
        }
        seam += stations.last().expect("stations").width_m;
        assert!(area > 0.0 && moment > 0.0, "a wedge board has no area");
        Self {
            leak_conductance_m3_s_pa: seam_conductance_per_m * seam,
            stations,
            board_length_m,
            grip_lever_m,
            dead_volume_m3,
            nozzle,
            inlet,
            air_temperature_k,
            volume_per_drive_m2: moment / board_length_m,
            effective_area_m2: moment / grip_lever_m,
            drive_ratio: grip_lever_m / board_length_m,
            board_area_m2: area,
            seam_length_m: seam,
        }
    }

    /// A piston chamber: bore area `area_m2`, drive coordinate the piston
    /// travel from closed (m). The same law with the pressure acting
    /// uniformly over the piston face (`A_eff` = bore area, ratio 1).
    pub fn piston(
        area_m2: f64,
        dead_volume_m3: f64,
        nozzle: Port,
        inlet: Port,
        leak_conductance_m3_s_pa: f64,
        air_temperature_k: f64,
    ) -> Self {
        assert!(area_m2 > 0.0 && dead_volume_m3 >= 0.0 && air_temperature_k > 0.0);
        Self {
            stations: Vec::new(),
            board_length_m: 0.0,
            grip_lever_m: 1.0,
            dead_volume_m3,
            nozzle,
            inlet,
            leak_conductance_m3_s_pa,
            air_temperature_k,
            volume_per_drive_m2: area_m2,
            effective_area_m2: area_m2,
            drive_ratio: 1.0,
            board_area_m2: area_m2,
            seam_length_m: 0.0,
        }
    }

    /// Grip-point travel per unit drive travel (dimensionless).
    pub fn drive_ratio(&self) -> f64 {
        self.drive_ratio
    }

    /// dV/d(drive) (m2).
    pub fn volume_per_drive_m2(&self) -> f64 {
        self.volume_per_drive_m2
    }

    /// The pressure area at the grip (m2), derived in `wedge`/`piston`.
    pub fn effective_area_m2(&self) -> f64 {
        self.effective_area_m2
    }

    /// Board area from the stations (m2).
    pub fn board_area_m2(&self) -> f64 {
        self.board_area_m2
    }

    /// Bag seam length from the board outline (m).
    pub fn seam_length_m(&self) -> f64 {
        self.seam_length_m
    }

    /// Chamber volume at drive coordinate `u` (m3): wedge tip gap or
    /// piston travel from closed.
    pub fn volume_m3(&self, u: f64) -> f64 {
        self.dead_volume_m3 + self.volume_per_drive_m2 * u.max(0.0)
    }

    /// Volume from measured gaps at the stations (m3), trapezoidal-exact
    /// for piecewise-linear width and gap (a pose off two board solids:
    /// gap(s) the distance between their inner faces at each station).
    pub fn volume_from_gaps_m3(&self, gaps_m: &[f64]) -> f64 {
        assert_eq!(gaps_m.len(), self.stations.len(), "one gap per station");
        let mut v = self.dead_volume_m3;
        for (w, g) in self.stations.windows(2).zip(gaps_m.windows(2)) {
            let d = w[1].along_m - w[0].along_m;
            v += d
                * (2.0 * w[0].width_m * g[0]
                    + w[0].width_m * g[1]
                    + w[1].width_m * g[0]
                    + 2.0 * w[1].width_m * g[1])
                / 6.0;
        }
        v
    }
}

/// What drives the chamber this step: where the hands (or a shaft, step 6)
/// mean the drive point, the grip spring that brings it there, and every
/// other generalized force in the drive coordinate (board weight, a
/// resting load). `target`/`bias` signs are in the +drive (opening)
/// direction; a hand pressing a wedge shut drives its target down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberDrive {
    /// Where the drive point is meant (m, drive coordinate).
    pub target_drive_m: f64,
    /// How fast the meant point moves (m/s, drive coordinate).
    pub target_velocity_m_s: f64,
    /// Grip stiffness at the grip point (N/m; `m w^2` of the grip law).
    pub grip_stiffness_n_per_m: f64,
    /// Grip damping at the grip point (N s/m; `2 m w` of the grip law).
    pub grip_damping_n_s_per_m: f64,
    /// The drive's force cap at the grip point (N): the hands' strength
    /// (ADR-0036) for hands, beyond which the drive stalls, never mints.
    pub grip_force_cap_n: f64,
    /// Other generalized forces in +drive (N): top-board weight referred
    /// to the drive coordinate, a stone resting on the board, and the like.
    pub bias_n: f64,
    /// Downstream (gas-lump side) pressure, gauge (Pa).
    pub downstream_gauge_pa: f64,
    /// Ambient absolute pressure (Pa).
    pub ambient_pressure_pa: f64,
}

/// What a measured-pose step is told (the server hands path): the volume
/// the built parts actually swept to, the grip force actually applied
/// (the booked pull, projected at the grip point, +opening), and the
/// other generalized force in the drive coordinate. Physics owns the
/// pose; the chamber owns the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredDrive {
    /// Grip force at the grip point (N, +opening).
    pub grip_force_n: f64,
    /// Work the grip did this tick (J), measured by the caller from its
    /// own grip path (booked pull × measured grip-point travel). The
    /// measured-volume step books this directly instead of inferring
    /// work from force × drive travel with the geometry's lever ratio:
    /// the caller's actual grip station (steered grips sit at the
    /// balance point, not necessarily the registered lever) is then
    /// honoured exactly, and pull/travel stay tick-consistent.
    pub hand_work_j: f64,
    /// Other generalized forces in +drive (N).
    pub bias_n: f64,
    /// Downstream (gas-lump side) pressure, gauge (Pa).
    pub downstream_gauge_pa: f64,
    /// Ambient absolute pressure (Pa).
    pub ambient_pressure_pa: f64,
}

/// One step's book (research 6.2): poses after the step, the pressure the
/// force balance earned, and every flow the ports passed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberOutput {
    /// Drive coordinate after the step (m).
    pub drive_m: f64,
    /// Gauge pressure after the step (Pa).
    pub pressure_pa: f64,
    /// Grip force at the grip point this step (N, +opening).
    pub grip_force_n: f64,
    /// Nozzle flow (m3/s, +out of the chamber).
    pub nozzle_flow_m3_s: f64,
    /// Inlet flow (m3/s, +into the chamber; the flap admits none outward).
    pub intake_flow_m3_s: f64,
    /// Seam leak flow (m3/s, +out; signed with the gauge pressure).
    pub leak_flow_m3_s: f64,
    /// Chamber volume after the step (m3).
    pub volume_m3: f64,
    /// Air held in the chamber after the step (mol).
    pub moles: f64,
    /// Boundary work done by the drive on the air this step at gauge
    /// pressure (J, +in; `−Σ p·ΔV` over the step's booked substeps).
    pub boundary_work_j: f64,
    /// Work of the inlet flow this step (J, `Σ p·V_in` booked; negative
    /// under suction, when the intake runs).
    pub intake_work_j: f64,
    /// Stored-air work increment this step (J): the exact remainder of
    /// the isothermal gauge books, `Σ (p/p_amb)·Δ(p·V)` over the booked
    /// substeps, so per step
    /// `boundary = stored + nozzle work + leak work - intake work`
    /// to the mole-book solver's tolerance (step 6's shaft ledger).
    pub stored_work_j: f64,
}

/// Chamber state and cumulative books. Volumes, moles and joules are
/// booked by finite difference over each step (ADR-0009 style: exchanged,
/// never a sampled rate), so every ledger closes to the solver's tolerance.
#[derive(Clone, Debug)]
pub struct Chamber {
    pub geom: ChamberGeom,
    drive_m: f64,
    pressure_pa: f64,
    moles: f64,
    grip_force_n: f64,
    /// Cumulative moles out through the nozzle (signed; a backflow under a
    /// pressurised downstream subtracts).
    pub nozzle_out_mol: f64,
    /// Cumulative moles drawn in at the inlet flap.
    pub intake_mol: f64,
    /// Cumulative moles leaked at the seams (signed with the gauge).
    pub leak_out_mol: f64,
    /// Cumulative work done by the drive at the grip point (J, signed
    /// along the actual travel: closing against pressure books positive).
    pub hand_work_j: f64,
    /// Cumulative work of the bias forces along the actual travel (J).
    pub bias_work_j: f64,
    /// Cumulative pressure work delivered through the nozzle (J).
    pub nozzle_work_j: f64,
    /// Cumulative pressure work lost at the seams (J).
    pub leak_work_j: f64,
    /// Cumulative moles booked in by direct transfer from another
    /// chamber (step 6's series composition: a pump chamber's nozzle
    /// book feeding a reservoir chamber). Signed, +in.
    pub transfer_in_mol: f64,
}

pub mod form;
mod step;

impl Chamber {
    /// A chamber at drive `initial_drive_m` (m), at ambient pressure.
    pub fn new(geom: ChamberGeom, initial_drive_m: f64, ambient_pressure_pa: f64) -> Self {
        assert!(initial_drive_m >= 0.0 && ambient_pressure_pa > 0.0);
        let volume = geom.volume_m3(initial_drive_m);
        Self {
            moles: ambient_pressure_pa * volume / (R * geom.air_temperature_k),
            geom,
            drive_m: initial_drive_m,
            pressure_pa: 0.0,
            grip_force_n: 0.0,
            nozzle_out_mol: 0.0,
            intake_mol: 0.0,
            leak_out_mol: 0.0,
            hand_work_j: 0.0,
            bias_work_j: 0.0,
            nozzle_work_j: 0.0,
            leak_work_j: 0.0,
            transfer_in_mol: 0.0,
        }
    }

    /// Drive coordinate now (m).
    pub fn drive_m(&self) -> f64 {
        self.drive_m
    }

    /// Gauge pressure now (Pa).
    pub fn pressure_pa(&self) -> f64 {
        self.pressure_pa
    }

    /// Grip force this step at the grip point (N, +opening).
    pub fn grip_force_n(&self) -> f64 {
        self.grip_force_n
    }

    /// Chamber volume now (m3).
    pub fn volume_m3(&self) -> f64 {
        self.geom.volume_m3(self.drive_m)
    }

    /// Air held now (mol).
    pub fn moles(&self) -> f64 {
        self.moles
    }

    /// The load torque this chamber lays on a shaft turning it (N m):
    /// virtual work, `tau = dp * dV/dtheta` (research 6.2/6.3). Step 6's
    /// drivetrain reads this entry point (named here so the shaft slice
    /// does not redesign the interface); `dv_dtheta` is the build's own
    /// `dV/dtheta` (m3/rad) from its crank geometry.
    pub fn shaft_load_torque_nm(&self, dv_dtheta_m3_per_rad: f64) -> f64 {
        self.pressure_pa * dv_dtheta_m3_per_rad
    }
}
