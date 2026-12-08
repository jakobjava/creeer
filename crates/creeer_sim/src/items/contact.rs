//! Physical contact profiles for hand tools and striking heads (`ADR-0046`).

use super::{Edge, Form};

/// A toothed or rotary working end on a [`super::Piece`], complementing [`Edge`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WorkingEnd {
    /// Toothed cutting blade: kerf width (m), tooth pitch (m), blade length (m), tip radius (m).
    Toothed {
        kerf: f64,
        pitch: f64,
        length: f64,
        tip: f64,
    },
    /// Rotary boring bit: bore radius (m) and helical pitch (m).
    Auger { radius: f64, pitch: f64 },
}

/// Unified physical contact geometry of any striking/working head (`ADR-0046`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContactProfile {
    /// Blunt striking face or point (hammer, cobble, pick point, fist).
    Blunt { tip_radius: f64 },
    /// Continuous cutting wedge (axe, adze, chisel, knapped stone flake).
    Wedge(Edge),
    /// Toothed kerf blade (bow saw, hand saw, circular sawblade).
    Toothed {
        kerf: f64,
        pitch: f64,
        length: f64,
        tip_radius: f64,
    },
    /// Rotary boring bit (auger, drill).
    Auger { radius: f64, pitch: f64 },
}

/// Derives the physical [`ContactProfile`] from a piece's geometry and working edge/end.
pub fn profile_of(form: Form, edge: Option<Edge>, working: Option<WorkingEnd>) -> ContactProfile {
    match working {
        Some(WorkingEnd::Toothed {
            kerf,
            pitch,
            length,
            tip,
        }) => ContactProfile::Toothed {
            kerf,
            pitch,
            length,
            tip_radius: tip,
        },
        Some(WorkingEnd::Auger { radius, pitch }) => ContactProfile::Auger { radius, pitch },
        None => match edge {
            Some(e) => ContactProfile::Wedge(e),
            None => ContactProfile::Blunt {
                tip_radius: 0.5 * form.extents()[2],
            },
        },
    }
}
