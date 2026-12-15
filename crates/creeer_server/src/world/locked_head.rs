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
    /// The face-mark style this head's point lays, if it is a marker
    /// point (`crate::solid::marks` constants; the piece's
    /// `WorkingEnd::Point` datum, locked with the rest): such a contact
    /// lays a mark and removes no volume, whatever the profile.
    pub mark_style: Option<u8>,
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
}
