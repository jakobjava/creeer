//! How thick a shaving an edge pushed along a surface takes (ADR-0130): Atkins' cutting of
//! ductile solids with separation work (*The Science and Engineering of Cutting*, 2009, ch. 3):
//! the push over the engaged edge pays for new surface `R` and for the shear of the chip, on
//! Merchant's shear plane. Drawn along itself as it is pushed, an edge parts the wood with less
//! push (his slice-push ratio, ch. 5). Every number is the wood's law's or the edge's own.

use super::calibration::edge_multiplier;
use crate::items::Edge;
use crate::solid::SolidBody;
use creeer_materials::MatterLaw;
use creeer_math::det;
use creeer_math::glam::DVec3;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

/// How steeply a hand holds the blade's lower side to the wood (rad: 5 degrees), so that the
/// edge and not its back rides on it.
const CLEARANCE: f64 = 0.087;
/// The thickest shaving a hand lets the edge dive to (m): it holds the angle, not the depth, and
/// eases off as the edge digs in.
pub const THICKEST: f64 = 0.5e-3;

/// The thickness (m) of the shaving `edge` takes off a surface of `solid` facing `normal`,
/// pushed with `force` (N) over `engaged` metres of itself, sliding `slice` metres along itself
/// for each it goes forward; `friction` is the pair's. None if the push does not part the wood.
pub fn shaving(
    solid: &SolidBody,
    law: &MatterLaw,
    edge: &Edge,
    normal: DVec3,
    (force, engaged): (f64, f64),
    slice: f64,
    friction: f64,
) -> Option<f64> {
    if !(force > 0.0 && engaged > 0.0 && slice.is_finite()) {
        return None;
    }
    // Shaving end grain severs the fibres, long grain parts them.
    let severs = solid.grain.map_or(0.0, |g| {
        let along = g.dot(normal);
        along * along
    });
    let mix = |along: f64, across: f64| along + (across - along) * severs;
    let parting = mix(law.r_par, law.r_perp) * edge_multiplier(edge.radius) / (1.0 + slice * slice);
    let flow = mix(law.tau_par, law.tau_perp);
    let rake = FRAC_PI_2 - edge.angle - CLEARANCE;
    let rubs = det::atan2(friction.max(0.0), 1.0);
    let shear = FRAC_PI_4 + 0.5 * (rake - rubs);
    let (s, c) = det::sin_cos(shear);
    let (ds, dc) = det::sin_cos(shear - rake);
    let strain = c / s + ds / dc;
    let kept = 1.0 - det::sin_cos(rubs).0 * s / (det::sin_cos(rubs - rake).1 * dc);
    if !(kept > 0.0 && strain > 0.0 && flow > 0.0) {
        return None;
    }
    let thick = (force / engaged * kept - parting) / (flow * strain);
    (thick > 0.0).then(|| thick.min(THICKEST))
}
