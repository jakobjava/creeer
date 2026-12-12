//! A swing's locked striking head (W3-4): what a blow strikes with, fixed when
//! the swing began. Split from `strikes.rs` for the line limit.

/// The striking head as it was when a swing began (W3-4 locking, plan T5): the
/// entity held then, its contact profile, its hardness (Pa) and its material id
/// (pair friction is resolved against the workpiece at the blow). Wear and
/// binding load are charged to `entity` at the blow, never to whatever else
/// the hands hold by then (review blocker 3). None on a swing: bare hands.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LockedHead {
    /// The held item entity locked (none only for a bare-hand lock).
    pub entity: Option<creeer_net::entity::EntityId>,
    pub profile: creeer_sim::items::ContactProfile,
    pub hardness_pa: f64,
    pub material: String,
}

impl LockedHead {
    /// The trip-hammer cam's head, interim (W3-5): a blunt face at a
    /// hard steel hammer's hardness — no held entity, told to nobody.
    /// W3-6 re-parameterises it from the hammer's own data.
    pub(super) fn cam() -> Self {
        Self {
            entity: None,
            profile: creeer_sim::items::ContactProfile::Blunt { tip_radius: 0.015 },
            hardness_pa: 6.0e9,
            material: String::new(),
        }
    }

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
