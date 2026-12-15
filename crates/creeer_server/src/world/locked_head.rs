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
    /// Unit edge axis (m/m) in the locked entity's frame: the head piece's
    /// thinnest form axis under its part turn (see [`edge_axis_of`]).
    pub edge_axis_piece: DVec3,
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

/// The edge axis of a wedge head piece: its form's thinnest axis (unit vector,
/// dimensionless), turned by the piece's part turn into the held entity's
/// frame. A blade piece is thin across its faces: the thinnest form axis is
/// the axis the wedge opens along, the direction the groove it ploughs runs
/// across the workpiece face (the sizing's `edge_dir`). Whether that axis
/// lies across or along the grain is the held pose's geometry (in the
/// at-side carry it lies across a standing stem's grain and along a lying
/// log's); rolling the tool a quarter turn about its haft swaps the two —
/// the player's Roll action, with no mode flag (GS-3). Ties take the
/// later axis (z, then y), so a rod's round section or a ball reads
/// deterministically. No wedge edge (blunt/toothed/auger profile): the
/// zero vector, and callers keep their across-grain fallback as before.
pub(super) fn edge_axis_of(form: Form, profile: ContactProfile, turn: DQuat) -> DVec3 {
    if !matches!(profile, ContactProfile::Wedge(_)) {
        return DVec3::ZERO;
    }
    // The form's own edges in its piece frame (m): a rod runs along x.
    let size = match form {
        Form::Block { size } | Form::Lump { size } => size,
        Form::Ball { radius } => DVec3::splat(2.0 * radius),
        Form::Rod { radius, length } => DVec3::new(length, 2.0 * radius, 2.0 * radius),
    };
    let (mut axis, mut thin) = (DVec3::Z, size.z);
    if size.y < thin {
        (axis, thin) = (DVec3::Y, size.y);
    }
    if size.x < thin {
        axis = DVec3::X;
    }
    turn * axis
}
