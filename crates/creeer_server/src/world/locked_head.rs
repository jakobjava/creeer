//! A swing's locked striking head (W3-4): what a blow strikes with, fixed when
//! the swing began. Split from `strikes.rs` for the line limit.

use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{ContactProfile, Form};

/// The striking head as it was when a swing began (W3-4 locking, plan T5): the
/// entity held then, its contact profile, its hardness (Pa) and its material id
/// (pair friction is resolved against the workpiece at the blow). Wear and
/// binding load are charged to `entity` at the blow, never to whatever else
/// the hands hold by then (review blocker 3). None on a swing: bare hands.
///
/// GS-3 (ADR-0071 D2b): `edge_axis_piece` rides along — the locked head's edge
/// axis in the locked entity's own frame, captured at lock time (identity
/// stays locked; the pose it is read under follows at the blow, like a body's
/// aim point). Zero: a head with no wedge edge (blunt, toothed, auger).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LockedHead {
    /// The held item entity locked (none only for a bare-hand lock).
    pub entity: Option<creeer_net::entity::EntityId>,
    pub profile: ContactProfile,
    pub hardness_pa: f64,
    pub material: String,
    /// Unit edge axis (m/m) in the locked entity's frame (see [`edge_axis_of`]).
    pub edge_axis_piece: DVec3,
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
            ContactProfile::Wedge(e) => e.radius,
            ContactProfile::Blunt { tip_radius } | ContactProfile::Toothed { tip_radius, .. } => {
                tip_radius
            }
            ContactProfile::Auger { radius, .. } => radius,
        }
    }
}

/// The edge axis of a wedge head piece, in the held entity's frame (unit
/// vector, dimensionless): the entity's haft axis, +x. The convention is
/// plain: a made thing's frame is defined haft-along-+x
/// (`items/assembly.rs`), and a blade's cutting edge runs along its haft —
/// the edge arc's mid-tangent is haft-parallel (the catalogue axe model's
/// bounds: haft, blade extension and thickness in the same three orders
/// as its head block). Shape and form are not consulted: every wedge head
/// gets +x — a single piece too, whose form's first axis is its entity
/// frame's +x (a piece whose form runs along y likewise gets +x; that is
/// the documented ADR Limit, no datum states a piece's edge direction).
/// The `turn` argument is kept so callers do not churn; the haft axis is
/// the assembly frame's whatever the part turn. In the at-side carry the
/// haft points where the body faces, across the grain of standing stems,
/// lying logs and laid boards alike — the notch every pin was played
/// from. Turning the held tool a quarter turn (the Turn action's yaw
/// about up) lays the haft, and with it the edge, along the grain: a
/// cleave. Rolling about the haft itself leaves the edge line where it
/// was, as it should. No wedge edge (blunt/toothed/auger profile): the
/// zero vector, and callers keep their across-grain fallback exactly as
/// before GS-3.
pub(super) fn edge_axis_of(_form: Form, profile: ContactProfile, _turn: DQuat) -> DVec3 {
    if matches!(profile, ContactProfile::Wedge(_)) {
        DVec3::X
    } else {
        DVec3::ZERO
    }
}
