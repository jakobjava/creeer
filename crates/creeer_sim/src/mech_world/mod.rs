//! Composable mechanical power primitives (G3.1, ADR-0045): bearings/axles, spur gears, pulleys,
//! belts, hand cranks, wind/water blades, winch drums, trip-hammer cams, and driven saw blades,
//! solved deterministically on [`creeer_mech::Drivetrain`] islands with Newton's-third-law
//! reactions back onto the host structures and rigid bodies.

mod edit;
mod gear_bore;
pub mod gear_link;
pub mod gear_measure;
mod gear_mount;
mod hole;
mod persist;
mod rotor;
mod solver;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_audit;
#[cfg(test)]
mod tests_audit2;
#[cfg(test)]
mod tests_audit3;
#[cfg(test)]
mod tests_chamber;
#[cfg(test)]
mod tests_chamber2;
#[cfg(test)]
mod tests_gate;
#[cfg(test)]
mod tests_hosts;
#[cfg(test)]
mod tests_measured_gear;
#[cfg(test)]
mod tests_measured_gear_mount;
#[cfg(test)]
mod tests_more;
#[cfg(test)]
mod tests_persist;
#[cfg(test)]
mod tests_rotor;
#[cfg(test)]
mod tests_saw;
mod topology;
mod topology_build;
mod topology_edges;
mod types;
mod validate;
mod work;
mod work_cam;
mod work_chamber;

pub use gear_link::{
    FitBand, GearMeasureCache, GearMeasureError, MeasuredGear, MeasuredLink, bore_phase,
    fit_band_for,
};
pub use gear_measure::measure_gear;
pub use gear_mount::MeasuredMountError;
pub use hole::Hole;
pub use rotor::{float_wheel_torque, flume_flow_sample, pocket_wheel_torque};
pub use solver::MechWorld;
pub use types::{
    BeltLink, BodyProbe, CamStrike, ChamberFlow, ElemKey, ElemState, HostPose, MechId, MechKind,
    MechPart, MechReaction, MountHost, RotorFlow, RotorGeom, SawDrag, SawHit, StepContext,
    StepOutput, belt_loop_length,
};
pub use work::{
    CRANK_PEAK_POWER, CRANK_STALL_TORQUE, blade_aerodynamics, crank_torque, winch_rope_force,
};
pub use work_cam::cam_phase;
pub use work_chamber::CrankBoardGeom;
