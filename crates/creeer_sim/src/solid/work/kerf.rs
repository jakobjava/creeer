//! The kerf a turning toothed disc takes from fibrous matter (ADR-0126): the band its rim has
//! reached, as deep as the shaft work delivered pays for. The specific energy of toothed work
//! is stated here once, for the disc and for a hand's stroke alike (`sizing`).

use super::calibration::{SEVERING_MIN_HARDNESS_PA, TOOTH_PITCH_REF_M};
use super::{Contact, WorkOutcome, head_wear};
use crate::items::ContactProfile;
use crate::solid::PlaneExtent;
use crate::solid::{FaceSurface, SolidBody, SolidCut};
use creeer_materials::MatterLaw;
use creeer_math::glam::DVec3;

/// How far behind the band's near edge the cut reaches (m): nothing but the kerf already open
/// lies there, and the dust between two bands goes with them.
const BEHIND: f64 = 2e-3;

/// The band of matter a disc's rim takes in one bite, in the solid's own frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KerfBite {
    /// The middle of its near edge, in the disc's plane.
    pub start: DVec3,
    /// The way the rim advances, and the disc's axis (unit, square to each other).
    pub into: DVec3,
    pub axis: DVec3,
    /// How deep it goes, and half its length across both (m).
    pub depth: f64,
    pub half_length: f64,
}

/// Work (J) toothed cutting takes per volume (m³) of `solid` removed when advancing along
/// `into` with teeth `pitch` (m) apart: the law's gross specific energy, less along the grain
/// (its rip factor), and by √(reference pitch / pitch) for coarser teeth, whose bigger chips
/// clear more matter per joule (GS-13, research L2; a degenerate pitch plans blind).
pub fn sawing_energy(solid: &SolidBody, law: &MatterLaw, into: DVec3, pitch: f64) -> f64 {
    let mut u = law.u_saw;
    if solid.grain.is_some_and(|g| into.dot(g).abs() > 0.7) {
        u *= law.saw_rip_factor;
    }
    if pitch > 0.0 && pitch.is_finite() {
        u *= (TOOTH_PITCH_REF_M / pitch).sqrt();
    }
    u.max(1.0)
}

/// Takes `bite` out of `solid` with the toothed head of `c`, charging the head its wear for
/// the contact's energy. The caller has sized the bite to the work done (`sawing_energy`).
///
/// # Errors
/// If the head has no teeth.
pub fn apply_kerf(
    solid: &mut SolidBody,
    c: &Contact,
    bite: &KerfBite,
) -> Result<WorkOutcome, &'static str> {
    let ContactProfile::Toothed { kerf, .. } = c.profile else {
        return Err("no teeth to cut a kerf with");
    };
    let half = 0.5 * (bite.depth + BEHIND);
    let cut = SolidCut::Plane {
        point: bite.start,
        normal: bite.axis,
        kerf,
        extent: Some(PlaneExtent {
            center: bite.start + bite.into * (half - BEHIND),
            along: bite.into,
            half_along: half,
            across: bite.axis.cross(bite.into),
            half_across: bite.half_length,
        }),
        surface: FaceSurface::CutWood,
    };
    let result = solid.apply(cut.clone());
    let wear_m3 = if result.removed_volume > 0.0 {
        head_wear(c.energy_j, c.hardness_pa.max(SEVERING_MIN_HARDNESS_PA), 1.0)
    } else {
        0.0
    };
    Ok(WorkOutcome {
        cut,
        changed: result.changed,
        removed_m3: result.removed_volume,
        wear_m3,
        chips: Vec::new(),
        shed: Vec::new(),
        reshaped: false,
    })
}
