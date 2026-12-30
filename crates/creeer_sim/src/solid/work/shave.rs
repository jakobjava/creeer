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
/// The thickest shaving a hand lets the edge dive to (m): it eases off before the wood runs ahead
/// of the edge as a split.
pub const THICKEST: f64 = 2.0e-3;

/// What a push over an edge can take off a wood's surface.
#[derive(Clone, Copy, Debug)]
pub struct Bite {
    /// What of the push goes into the cut (N).
    push: f64,
    /// What parting the wood takes, a metre of edge (N/m), and what bending the shaving away
    /// does, a metre of edge and of thickness (N/m2).
    parting: f64,
    flow: f64,
}

impl Bite {
    /// `edge` pushed with `force` (N) over a surface of `solid` facing `normal`, sliding `slice`
    /// metres along itself for each it goes forward; `friction` is the pair's. None if the edge
    /// cannot cut so.
    pub fn of(
        solid: &SolidBody,
        law: &MatterLaw,
        edge: &Edge,
        normal: DVec3,
        force: f64,
        slice: f64,
        friction: f64,
    ) -> Option<Self> {
        if !(force > 0.0 && slice.is_finite()) {
            return None;
        }
        // Shaving end grain severs the fibres, long grain parts them.
        let severs = solid.grain.map_or(0.0, |g| {
            let along = g.dot(normal);
            along * along
        });
        let mix = |along: f64, across: f64| along + (across - along) * severs;
        let parting =
            mix(law.r_par, law.r_perp) * edge_multiplier(edge.radius) / (1.0 + slice * slice);
        let flow = mix(law.tau_par, law.tau_perp);
        let rake = FRAC_PI_2 - edge.angle - CLEARANCE;
        let rubs = det::atan2(friction.max(0.0), 1.0);
        let shear = FRAC_PI_4 + 0.5 * (rake - rubs);
        let (s, c) = det::sin_cos(shear);
        let (ds, dc) = det::sin_cos(shear - rake);
        let strain = c / s + ds / dc;
        let kept = 1.0 - det::sin_cos(rubs).0 * s / (det::sin_cos(rubs - rake).1 * dc);
        (kept > 0.0 && strain > 0.0 && flow > 0.0).then_some(Self {
            push: force * kept,
            parting,
            flow: flow * strain,
        })
    }

    /// How deep the edge goes, the wood's surface being `lies` deep (m, in any order) at places
    /// `apart` along it: it rides on what stands highest, and as that comes off more of it is on
    /// the wood, until the push is used up. None if it does not part the wood.
    pub fn goes(&self, lies: &mut [f64], apart: f64) -> Option<f64> {
        lies.sort_by(f64::total_cmp);
        let first = *lies.first()?;
        // Over the k highest places: push = k*apart*(parting + flow*(level - their mean)).
        let (mut sum, mut on, mut level) = (0.0, 0.0, first);
        for (k, &lie) in lies.iter().enumerate() {
            if k > 0 && lie >= level {
                break;
            }
            on += apart;
            sum += lie * apart;
            // (More wood than the push parts: it stays on top of that.)
            level = ((self.push - on * self.parting + self.flow * sum) / (self.flow * on)).max(lie);
        }
        let level = level.min(first + THICKEST);
        (level > first).then_some(level)
    }

    /// The thickest shaving it takes where all of `wide` metres of edge are on the wood (m).
    pub fn most(&self, wide: f64) -> f64 {
        self.goes(&mut [0.0], wide).unwrap_or(0.0)
    }

    /// How deep below where it was the edge may be after `forward` metres on: it goes down no
    /// steeper than it is held.
    pub fn dives(forward: f64) -> f64 {
        CLEARANCE * forward
    }
}
