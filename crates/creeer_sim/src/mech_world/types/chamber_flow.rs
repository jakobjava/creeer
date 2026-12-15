//! The per-step chamber record (split from `types.rs` for the
//! 400-line gate; G3.2 step 6).

use super::MechId;

/// One chamber's booked flows and work this step: moles through each
/// port, the port pressure works, the stored-air work increment and
/// the shaft work booked in — the per-step record a downstream
/// consumer (a hearth port, a ledger) reads. `reservoir` marks the
/// second chamber in a series pair (its `transfer_mol` is what the
/// pump chamber booked out to it this step); `axle` is the shaft a
/// pump chamber lays its load torque on (`None` for the reservoir
/// stage, which no shaft turns). Runtime only: nothing here
/// persists, exactly like `SawHit`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberFlow {
    pub assembly: u32,
    pub axle: Option<MechId>,
    pub reservoir: bool,
    /// Moles out through the nozzle this step (signed; a backflow
    /// under a pressurised downstream subtracts).
    pub nozzle_mol: f64,
    /// Moles in through the inlet flap this step.
    pub intake_mol: f64,
    /// Moles leaked at the seams this step (signed with the gauge).
    pub leak_mol: f64,
    /// Moles transferred in from the pump chamber this step
    /// (reservoir stage only; zero for the pump stage).
    pub transfer_mol: f64,
    /// Gauge pressure after the step (Pa).
    pub pressure_pa: f64,
    /// Chamber volume after the step (m3).
    pub volume_m3: f64,
    /// Drive coordinate after the step (m).
    pub drive_m: f64,
    /// Shaft work booked in this step (J, +in; pump stage only):
    /// the load torque the drivetrain solved against, times the
    /// shaft travel it actually made.
    pub shaft_work_j: f64,
    /// Bias (board-weight) work booked this step (J).
    pub bias_work_j: f64,
    /// Pressure-volume work delivered through the nozzle (J).
    pub nozzle_work_j: f64,
    /// Pressure-volume work lost at the seams (J).
    pub leak_work_j: f64,
    /// Inlet-flow work this step (J; negative under suction).
    pub intake_work_j: f64,
    /// Stored-air work increment this step (J): with the flow works
    /// it closes the boundary-work book exactly (see `ChamberOutput`).
    pub stored_work_j: f64,
    /// Boundary work of the pressure on the swept volume (J, +in).
    pub boundary_work_j: f64,
}
