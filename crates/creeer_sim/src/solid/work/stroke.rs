//! One tick of a dragged/pushed stroke's delivered energy (J): the motion
//! source prices its tick here (ADR-00XX), as further docs on the fn say.

use super::calibration::{SEVER_PRESSURE_RATIO, edge_multiplier};
use crate::items::ContactProfile;
use creeer_materials::MatterLaw;
use creeer_math::det;

/// Stroke energy (J) of one tick of a dragged/pushed contact (research
/// `g3-drafting-jig` §4 step 6, ADR-00XX): the hand's travel (m) along
/// the stroke times the lesser of the contact's resisting force and the
/// arms' force `arm_n` (N, the carry law's strength) — so feed emerges
/// from hand speed against resistance, never a scripted rate, and the
/// same `apply_contact` sizing prices the cut. Resisting force:
/// - toothed: `u_saw · kerf · depth_engaged`, floored at tooth pitch;
/// - wedge: `2·σ̄·m_r·L_eng·(tan(θ/2)+μ)·bite` (the driving integral's derivative).
///
/// Other profiles price 0; zero/non-finite travel or arm prices
/// nothing. The rip factor stays in `plan`: same force, wood yields more.
pub(super) fn stroke_energy(
    law: &MatterLaw,
    profile: ContactProfile,
    friction: f64,
    engaged_m: f64,
    edge_span_m: f64,
    travel_m: f64,
    arm_n: f64,
) -> f64 {
    let gt_zero = |v: f64| v.partial_cmp(&0.0) == Some(std::cmp::Ordering::Greater);
    if !gt_zero(travel_m) || !gt_zero(arm_n) {
        return 0.0;
    }
    let resist_n = match profile {
        ContactProfile::Toothed { kerf, pitch, .. } => {
            law.u_saw.max(1.0) * kerf.max(0.0) * engaged_m.max(pitch.max(0.0))
        }
        ContactProfile::Wedge(wedge) => {
            if wedge.length <= 0.0 || engaged_m <= 0.0 {
                return 0.0;
            }
            let engaged_edge = wedge.length.min(edge_span_m.max(0.0)).max(0.005);
            let sigma_bar = law.f_c_perp.max(0.0) * SEVER_PRESSURE_RATIO;
            let tan_half = det::tan((0.5 * wedge.angle).clamp(0.02, 1.20));
            2.0 * sigma_bar
                * edge_multiplier(wedge.radius)
                * engaged_edge
                * (tan_half + friction.max(0.0))
                * engaged_m
        }
        ContactProfile::Blunt { .. } | ContactProfile::Auger { .. } => return 0.0,
    };
    if !resist_n.is_finite() || resist_n <= 0.0 {
        0.0
    } else {
        resist_n.min(arm_n) * travel_m
    }
}
