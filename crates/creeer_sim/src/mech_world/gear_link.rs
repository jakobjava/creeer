//! A mounted measured gear's runtime link to its solid and the derivation
//! cache (ADR-0060 pattern): which entity's cells the gear is, at which
//! revision it was measured, and the bore frame in solid-local coordinates.
//! Runtime only — a save keeps the solid as ordinary matter (SOLI/WRLD) and
//! the gear part at its measured numbers; the link is re-discovered from
//! that matter on load, never stored.

use super::gear_measure::measure_gear;
use crate::solid::SolidBody;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use std::collections::BTreeMap;

/// What measuring a solid found, in SI units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredGear {
    /// Pitch radius (m): mean over teeth of (root + tip) / 2.
    pub pitch_radius: f64,
    /// Root radius (m): mean of the per-tooth gap-centre readings.
    pub root_radius: f64,
    /// Tip radius (m): mean of the per-tooth lobe maxima.
    pub tip_radius: f64,
    /// Count of tip lobes in the projected outline (a missing tooth counts
    /// missing).
    pub teeth: u16,
    /// Bore radius (m): mean radius of the fitted bore circle.
    pub bore_radius: f64,
    /// Bore axis (unit vector, solid-local frame) the measure was taken in.
    pub bore_axis: DVec3,
    /// A point on the bore axis (solid-local, m): the bore circle's centre in
    /// the centroid plane (the axis foot nearest the centroid).
    pub bore_centre: DVec3,
    /// Mass (kg), exact from the cells.
    pub mass: f64,
    /// Moment of inertia about the bore axis (kg·m²), exact from the cells'
    /// inertia tensor by the parallel-axis shift to the bore line.
    pub inertia_bore: f64,
    /// Distance (m) from the centroid to the bore axis: the gear's
    /// eccentricity as made. Reported, never corrected away.
    pub eccentricity: f64,
    /// Axial extent along the bore axis (m).
    pub thickness: f64,
}

/// Why a solid does not measure as a gear. Every variant carries the measured
/// numbers behind the refusal, so the player-facing reason is a measurement,
/// never a part name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GearMeasureError {
    /// The bore axis handed in is zero or non-finite.
    DegenerateAxis,
    /// No cells, or no mass.
    EmptySolid,
    /// No inward-facing bore wall ring, or too little of the circle covered.
    NoBore,
    /// The bore wall does not fit one circle (RMS residual, m).
    BoreNotRound { residual_m: f64 },
    /// Bore nearly as large as the gear: no rim left to carry teeth.
    BoreTooLarge { bore_radius: f64, tip_radius: f64 },
    /// Outline amplitude (tip − root, m) too small to be teeth.
    NoTeeth { amplitude_m: f64 },
    /// Lobes counted, but fewer than three can mesh as a gear.
    TooFewTeeth { teeth: u16 },
}

impl GearMeasureError {
    /// One plain sentence with the measured numbers, for mount refusals.
    pub fn reason(&self) -> String {
        match *self {
            Self::DegenerateAxis => "no bore axis to measure in".into(),
            Self::EmptySolid => "the solid has no matter to measure".into(),
            Self::NoBore => "no round bore for a shaft".into(),
            Self::BoreNotRound { residual_m } => {
                format!("bore is not one circle ({:.1} mm off)", residual_m * 1000.0)
            }
            Self::BoreTooLarge {
                bore_radius,
                tip_radius,
            } => format!(
                "bore {:.1} mm leaves no rim inside {:.1} mm tips",
                bore_radius * 1000.0,
                tip_radius * 1000.0
            ),
            Self::NoTeeth { amplitude_m } => {
                format!(
                    "outline varies only {:.1} mm: no teeth",
                    amplitude_m * 1000.0
                )
            }
            Self::TooFewTeeth { teeth } => format!("only {teeth} tooth lobes in the outline"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasuredLink {
    /// Server entity id of the gear's solid.
    pub entity: u32,
    /// Solid revision the stored numbers were measured from.
    pub revision: u32,
    /// Bore axis in the solid's frame (unit).
    pub bore_axis: DVec3,
    /// Bore centre point in the solid's frame (m).
    pub bore_centre: DVec3,
    /// Spin phase (rad): the bore basis's angle in the shaft frame at mount,
    /// so the solid's drawn turn is its as-mounted turn plus the shaft spin.
    pub phase: f64,
    /// Inertia about the bore axis (kg·m²) at measure time.
    pub inertia: f64,
}

impl MeasuredLink {
    /// The shaft basis `(u, v, axis)` spun by `angle` (rad) — the same
    /// right-handed construction the client draws rotors with, in `f64`.
    fn shaft_basis(axis: DVec3, angle: f64) -> (DVec3, DVec3, DVec3) {
        let w = axis.normalize_or(DVec3::X);
        let ref_v = if w.y.abs() < 0.9 { DVec3::Y } else { DVec3::Z };
        let u0 = ref_v.cross(w).normalize_or(w.any_orthonormal_vector());
        let v0 = w.cross(u0);
        let (s, c) = det::sin_cos(angle);
        (u0 * c + v0 * s, -u0 * s + v0 * c, w)
    }

    /// The solid's world `(position, turn)` when its shaft centre is at
    /// `shaft_pos` along `shaft_axis` spun by `angle`: the bore centre lands
    /// on the shaft point and the bore axis on the shaft axis, exactly.
    pub fn pose(&self, shaft_pos: DVec3, shaft_axis: DVec3, angle: f64) -> (DVec3, DQuat) {
        let ub = self.bore_axis.any_orthonormal_vector();
        let vb = self.bore_axis.cross(ub);
        let bore_basis = creeer_math::glam::DMat3::from_cols(ub, vb, self.bore_axis);
        let (u, v, w) = Self::shaft_basis(shaft_axis, angle + self.phase);
        let shaft_basis = creeer_math::glam::DMat3::from_cols(u, v, w);
        let turn = DQuat::from_mat3(&(shaft_basis * bore_basis.transpose())).normalize();
        (shaft_pos - turn * self.bore_centre, turn)
    }
}

/// The bore basis's phase in a shaft frame: the signed angle from the shaft
/// basis's `u` at `shaft_angle` to the world bore basis `u` (the solid's
/// local basis turned by its mount orientation `turn`).
pub fn bore_phase(
    bore_axis_local: DVec3,
    mount_turn: DQuat,
    shaft_axis: DVec3,
    shaft_angle: f64,
) -> f64 {
    let ub_world = mount_turn * bore_axis_local.any_orthonormal_vector();
    let (u0, v0, _) = MeasuredLink::shaft_basis(shaft_axis, shaft_angle);
    det::atan2(ub_world.dot(v0), ub_world.dot(u0))
}

/// Derivation cache by solid revision (the decode-once pattern of ADR-0060):
/// an unchanged revision with the same bore axis returns the stored measure
/// without re-deriving; a revision change (a cut through the gear) derives
/// again. Keyed by the caller's entity id — the solid's own identity outside
/// the sim.
#[derive(Clone, Debug, Default)]
pub struct GearMeasureCache {
    entries: BTreeMap<(u32, u32), (DVec3, Result<MeasuredGear, GearMeasureError>)>,
    derivations: u64,
}

impl GearMeasureCache {
    /// The stored measure for `entity`'s solid at its current revision.
    pub fn measure(
        &mut self,
        entity: u32,
        solid: &SolidBody,
        axis: DVec3,
    ) -> Result<MeasuredGear, GearMeasureError> {
        let key = (entity, solid.revision);
        if let Some((cached_axis, out)) = self.entries.get(&key)
            && cached_axis.dot(axis.normalize_or(DVec3::ZERO)).abs() > 1.0 - 1e-9
        {
            return *out;
        }
        self.derivations += 1;
        let out = measure_gear(solid, axis);
        self.entries.insert(key, (axis, out));
        out
    }

    /// How many derivations have actually run (the cache test's counter).
    pub fn derivations(&self) -> u64 {
        self.derivations
    }

    /// Drops one entity's entries (its solid left the world).
    pub fn forget(&mut self, entity: u32) {
        self.entries.retain(|&(e, _), _| e != entity);
    }
}
