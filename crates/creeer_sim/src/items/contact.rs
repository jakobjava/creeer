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
    /// A forged point or blade face ground to a stated radius (W3-4): a pick's point
    /// (3 mm) or a shovel blade's edge (1 mm) on a head whose block form is thicker.
    /// `tip` is the striking radius (m), as a toothed end's is; the profile it drives
    /// is blunt, at that radius. `mark` is the style of face mark this point
    /// lays when pressed to matter (`crate::solid::marks` constants), or
    /// `None` — a pick's point (`None`) cuts and bruises but lays no mark;
    /// a scribe's/awl's point (`Some`) lays marks and removes nothing.
    Point { tip: f64, mark: Option<u8> },
}

impl WorkingEnd {
    /// The face-mark style this end lays (`crate::solid::marks`
    /// constants), if any: the one datum a contact reads to know a point
    /// marks rather than works (never a tool identity, LAWS 7).
    pub fn mark_style(&self) -> Option<u8> {
        match self {
            Self::Point { mark, .. } => *mark,
            Self::Toothed { .. } | Self::Auger { .. } => None,
        }
    }
}

/// Unified physical contact geometry of any striking/working head (`ADR-0046`).
/// All lengths are metres; an [`Edge`]'s angle is its included angle in
/// radians (`Edge::angle`), its `length` the edge's extent (m) and its
/// `radius` the edge tip's radius (m: honed steel ≈10 µm, a used ground
/// stone ≈100 µm, a rolled edge ≈1 mm). Work sizing lives in
/// [`crate::solid::work::apply_contact`] (`docs/research/tool-work-calibration.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContactProfile {
    /// Blunt striking face or point (hammer, cobble, pick point, fist);
    /// `tip_radius` (m) is the striking face's radius.
    Blunt { tip_radius: f64 },
    /// Continuous cutting wedge (axe, adze, chisel, knapped stone flake).
    Wedge(Edge),
    /// Toothed kerf blade (bow saw, hand saw, circular sawblade): kerf
    /// width (m), tooth pitch (m), blade length (m), tooth tip radius (m).
    Toothed {
        kerf: f64,
        pitch: f64,
        length: f64,
        tip_radius: f64,
    },
    /// Rotary boring bit (auger, drill): bore radius and helical pitch (m).
    Auger { radius: f64, pitch: f64 },
}

impl ContactProfile {
    /// How wide a file it is (m): teeth over a width more than they are apart rub the wood away under
    /// all of it, and no kerf of their own guides them (ADR-0151); a saw's are none.
    pub fn files(&self) -> Option<f64> {
        match self {
            Self::Toothed { kerf, pitch, .. } if kerf > pitch => Some(*kerf),
            _ => None,
        }
    }

    /// How far apart its teeth are and how wide a kerf they cut (m; 0, 0: it has none).
    pub fn teeth(&self) -> (f64, f64) {
        match self {
            Self::Toothed { kerf, pitch, .. } => (*pitch, *kerf),
            _ => (0.0, 0.0),
        }
    }
}

/// Whether a head engages a dragged/pushed stroke (ADR-00XX round 1):
/// a marker point (lays marks), a toothed blade or a continuous wedge
/// — the profiles a streamed aim can work with — and a rotary auger
/// bit, whose streamed aims turn it about the locked bore axis
/// (`drag_rotary.rs`). The one predicate: the server judges sessions
/// by it and replicates it on the held item (`ItemLook::drag_engages`)
/// so the client never suppresses an ordinary strike for a head that
/// cannot drag. Plain blunt heads do not engage here.
pub fn engages_drag(profile: &ContactProfile, mark_style: Option<u8>) -> bool {
    mark_style.is_some()
        || matches!(
            profile,
            ContactProfile::Toothed { .. }
                | ContactProfile::Wedge(_)
                | ContactProfile::Auger { .. }
        )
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
        Some(WorkingEnd::Point { tip, .. }) => ContactProfile::Blunt { tip_radius: tip },
        None => match edge {
            Some(e) => ContactProfile::Wedge(e),
            None => ContactProfile::Blunt {
                tip_radius: 0.5 * form.extents()[2],
            },
        },
    }
}
