//! A swing's locked striking head (W3-4): what a blow strikes with, fixed when
//! the swing began. Split from `strikes.rs` for the line limit.

/// The striking head as it was when a swing began (W3-4 locking, plan T5): its
/// contact profile, its hardness (Pa) and its material id (pair friction is
/// resolved against the workpiece at the blow). None on a swing: bare hands.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LockedHead {
    pub profile: creeer_sim::items::ContactProfile,
    pub hardness_pa: f64,
    pub material: String,
}

impl LockedHead {
    /// The radius of what strikes (m): its edge's, its point's/tooth's, a face's.
    pub fn tip_radius(&self) -> f64 {
        match self.profile {
            creeer_sim::items::ContactProfile::Wedge(e) => e.radius,
            creeer_sim::items::ContactProfile::Blunt { tip_radius }
            | creeer_sim::items::ContactProfile::Toothed { tip_radius, .. } => tip_radius,
            creeer_sim::items::ContactProfile::Auger { radius, .. } => radius,
        }
    }

    /// Its cutting edge, if it has one.
    pub fn edge(&self) -> Option<creeer_sim::items::Edge> {
        match self.profile {
            creeer_sim::items::ContactProfile::Wedge(e) => Some(e),
            _ => None,
        }
    }
}
