//! Pen & paper 2D drafting (G3.0, ADR-0044): a [`Folio`] is a collection of named 2D [`Sheet`]s
//! drawn on white drafting paper (metric units, orthogonal planes with meter offsets) and
//! projected into 3D space when staked on site for Litematica-style build guides and snapping.

use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// Largest sheet coordinate or offset a loaded drawing may hold (m): a building
/// drawn on paper sits within a few hundred metres of its folio origin.
pub(crate) const MAX_COORD: f64 = 500.0;
/// Longest member a loaded drawing may hold (m).
pub(crate) const MAX_MEMBER_LENGTH: f64 = 1000.0;
/// Largest drawn cross-section side a loaded drawing may hold (m): timber and
/// stone sections are centimetres to a few decimetres; 2 m is generous headroom.
pub(crate) const MAX_SECTION: f64 = 2.0;

pub(crate) fn finite_in(v: f64, max: f64) -> bool {
    v.is_finite() && v.abs() <= max
}

pub(crate) fn positive_in(v: f64, max: f64) -> bool {
    v.is_finite() && v > 0.0 && v <= max
}

/// Which orthogonal plane of an assembly a 2D sheet lies in (assembly local frame: `+X` length,
/// `+Y` up, `+Z` width).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SheetPlane {
    /// Vertical side elevation: `u` along `+X` (length), `v` along `+Y` (height), offset along `+Z`.
    #[default]
    Side,
    /// Vertical front/end elevation: `u` along `+Z` (width), `v` along `+Y` (height), offset along `+X`.
    Front,
    /// Horizontal top plan: `u` along `+X` (length), `v` along `+Z` (width), offset along `+Y`.
    Top,
}

impl SheetPlane {
    /// Human-readable label for the sheet tab bar.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Side => "Side (XZ)",
            Self::Front => "Front (YZ)",
            Self::Top => "Top (Plan)",
        }
    }

    /// Short axis names `(u_label, v_label, offset_label)` in meters.
    pub const fn axes_labels(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Side => ("Length (m)", "Height (m)", "Width offset (m)"),
            Self::Front => ("Width (m)", "Height (m)", "Length offset (m)"),
            Self::Top => ("Length (m)", "Width (m)", "Height (m)"),
        }
    }

    /// Unit basis `(axis_u, axis_v, normal)` in assembly local space.
    pub const fn basis(self) -> (DVec3, DVec3, DVec3) {
        match self {
            Self::Side => (DVec3::X, DVec3::Y, DVec3::Z),
            Self::Front => (DVec3::Z, DVec3::Y, DVec3::X),
            Self::Top => (DVec3::X, DVec3::Z, DVec3::Y),
        }
    }

    /// Projects an assembly-local 3D point into `(u, v, signed_distance_from_plane)`.
    pub fn project(self, local: DVec3, offset: f64) -> ([f64; 2], f64) {
        let (au, av, n) = self.basis();
        ([local.dot(au), local.dot(av)], local.dot(n) - offset)
    }
}

/// Pencil construction geometry on a 2D sheet (never projects as a buildable member).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Guide {
    Line { a: [f64; 2], b: [f64; 2] },
    Circle { centre: [f64; 2], radius: f64 },
}

/// A planned structural member drawn to real metric scale on a 2D [`Sheet`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlannedMember {
    /// Start point `(u, v)` in meters on the sheet.
    pub start: [f64; 2],
    /// End point `(u, v)` in meters on the sheet.
    pub end: [f64; 2],
    /// In-plane width drawn on the 2D sheet (m).
    pub width: f64,
    /// Out-of-plane thickness perpendicular to the sheet (m).
    pub thickness: f64,
    /// Optional part name from the kit/catalog (e.g. `"stringer"`, `"deck board"`).
    #[serde(default)]
    pub part_name: Option<String>,
    /// Whether the rectangular cross-section is oriented on edge relative to its resting face.
    #[serde(default)]
    pub on_edge: bool,
}

impl PlannedMember {
    /// Length of the planned member in meters.
    pub fn length(&self) -> f64 {
        let du = self.end[0] - self.start[0];
        let dv = self.end[1] - self.start[1];
        creeer_math::det::hypot(du, dv)
    }

    /// Angle in radians in sheet `(u, v)` space (`atan2(dv, du)`).
    pub fn angle(&self) -> f64 {
        creeer_math::det::atan2(self.end[1] - self.start[1], self.end[0] - self.start[0])
    }

    /// Midpoint `(u, v)` on the sheet.
    pub fn midpoint(&self) -> [f64; 2] {
        [
            0.5 * (self.start[0] + self.end[0]),
            0.5 * (self.start[1] + self.end[1]),
        ]
    }
}

/// A 2D member projected into 3D world space for rendering chalk guides and blueprint snapping.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldSlot {
    pub sheet: usize,
    pub member: usize,
    pub centre: DVec3,
    /// Right-handed rotation: local `+X` along member length, local `+Y` in-plane width,
    /// local `+Z` out-of-plane thickness.
    pub turn: DQuat,
    /// Half-extents `(length/2, width/2, thickness/2)` in local `turn` axes.
    pub half: DVec3,
    pub start: DVec3,
    pub end: DVec3,
    pub length: f64,
    pub part_name: Option<String>,
}

impl WorldSlot {
    /// Unit vector along the slot's length (`start -> end`).
    pub fn axis(&self) -> DVec3 {
        self.turn * DVec3::X
    }

    /// The eight world-space corners of the slot's oriented bounding box.
    pub fn corners(&self) -> [DVec3; 8] {
        let h = self.half;
        let signs = [
            DVec3::new(-h.x, -h.y, -h.z),
            DVec3::new(h.x, -h.y, -h.z),
            DVec3::new(h.x, h.y, -h.z),
            DVec3::new(-h.x, h.y, -h.z),
            DVec3::new(-h.x, -h.y, h.z),
            DVec3::new(h.x, -h.y, h.z),
            DVec3::new(h.x, h.y, h.z),
            DVec3::new(-h.x, h.y, h.z),
        ];
        signs.map(|s| self.centre + self.turn * s)
    }
}

/// A faint 2D reference marker on the active sheet showing where a member from another sheet in
/// the same [`Folio`] intersects the active sheet's plane.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossRef {
    pub at: [f64; 2],
    pub half_u: f64,
    pub half_v: f64,
    pub sheet_name: String,
}

/// One 2D white-paper drawing sheet inside a [`Folio`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    pub plane: SheetPlane,
    /// Signed offset along `plane`'s normal (m).
    pub offset: f64,
    #[serde(default)]
    pub guides: Vec<Guide>,
    #[serde(default)]
    pub members: Vec<PlannedMember>,
}

impl Sheet {
    /// Creates an empty 2D sheet on `plane` at `offset` meters.
    pub fn new(name: impl Into<String>, plane: SheetPlane, offset: f64) -> Self {
        Self {
            name: name.into(),
            plane,
            offset,
            guides: Vec::new(),
            members: Vec::new(),
        }
    }

    /// Converts 2D sheet coordinates `(u, v)` into assembly-local 3D coordinates.
    pub fn to_local(&self, u: f64, v: f64) -> DVec3 {
        let (au, av, n) = self.plane.basis();
        au * u + av * v + n * self.offset
    }

    /// Converts 2D sheet coordinates `(u, v)` into world coordinates for a staked `origin`.
    pub fn to_world(&self, origin: Frame64, u: f64, v: f64) -> DVec3 {
        origin.transform_point(self.to_local(u, v))
    }

    /// Mirrors all guides and members horizontally across `u = axis_u`.
    pub fn mirror_u(&mut self, axis_u: f64) {
        let flip = |p: [f64; 2]| [2.0 * axis_u - p[0], p[1]];
        for g in &mut self.guides {
            match g {
                Guide::Line { a, b } => {
                    *a = flip(*a);
                    *b = flip(*b);
                }
                Guide::Circle { centre, .. } => *centre = flip(*centre),
            }
        }
        for m in &mut self.members {
            m.start = flip(m.start);
            m.end = flip(m.end);
        }
    }

    /// Projects all valid (non-degenerate) members of this sheet into 3D [`WorldSlot`]s.
    /// A non-finite or absurd member (reachable only before validation, e.g. built
    /// in code) is skipped rather than staking a NaN-centre slot drawn every frame:
    /// `len < 1e-4` is false for NaN, so finiteness is asked for explicitly.
    pub fn world_slots(&self, sheet_idx: usize, origin: Frame64) -> Vec<WorldSlot> {
        if !self.offset.is_finite() {
            return Vec::new();
        }
        let (au, av, _) = self.plane.basis();
        let plane_normal = au.cross(av).normalize();
        let mut out = Vec::with_capacity(self.members.len());
        for (member_idx, m) in self.members.iter().enumerate() {
            if !m.start.iter().chain(&m.end).all(|v| v.is_finite())
                || !m.width.is_finite()
                || !m.thickness.is_finite()
            {
                continue;
            }
            let len = m.length();
            if !len.is_finite() || len < 1e-4 || len > MAX_MEMBER_LENGTH {
                continue;
            }
            let local_a = self.to_local(m.start[0], m.start[1]);
            let local_b = self.to_local(m.end[0], m.end[1]);
            let start = origin.transform_point(local_a);
            let end = origin.transform_point(local_b);
            let centre = 0.5 * (start + end);
            let x_local = (local_b - local_a) / len;
            let y_local = plane_normal.cross(x_local).normalize();
            let z_local = x_local.cross(y_local).normalize();
            let local_turn = DQuat::from_mat3(&DMat3::from_cols(x_local, y_local, z_local));
            let turn = (origin.rotation * local_turn).normalize();
            out.push(WorldSlot {
                sheet: sheet_idx,
                member: member_idx,
                centre,
                turn,
                half: DVec3::new(
                    0.5 * len,
                    0.5 * m.width.max(0.01),
                    0.5 * m.thickness.max(0.01),
                ),
                start,
                end,
                length: len,
                part_name: m.part_name.clone(),
            });
        }
        out
    }
}

/// A named collection of 2D [`Sheet`]s representing one 3D assembly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folio {
    pub name: String,
    pub sheets: Vec<Sheet>,
}

impl Folio {
    /// Creates a new Folio with one empty `Side` elevation sheet.
    pub fn blank(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            sheets: vec![Sheet::new("Side Elevation", SheetPlane::Side, 0.0)],
        }
    }

    /// Serialises this Folio to pretty RON text.
    ///
    /// # Errors
    /// If RON formatting fails.
    pub fn to_ron(&self) -> Result<String, String> {
        let pretty = ron::ser::PrettyConfig::new()
            .depth_limit(4)
            .separate_tuple_members(true);
        ron::ser::to_string_pretty(self, pretty).map_err(|e| e.to_string())
    }

    /// Parses a Folio from RON text, rejecting any drawing the pad could not have
    /// produced safely: a shared or hand-edited file may carry `NaN`/`inf` coordinates,
    /// a negative width (which the eraser can then never hit) or an absurd length,
    /// and such a member would stake NaN slots drawn every frame and could be removed
    /// only by clearing the page. Validation is at this boundary, once, so every
    /// consumer downstream may assume finite, positive, sane values.
    ///
    /// # Errors
    /// If the text is not valid RON, does not match [`Folio`], or holds an
    /// out-of-range value.
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let folio: Self = ron::from_str(text).map_err(|e| e.to_string())?;
        folio.validate()?;
        Ok(folio)
    }

    /// Projects either one sheet (`Some(idx)`) or all sheets (`None`) into 3D [`WorldSlot`]s.
    pub fn world_slots(&self, origin: Frame64, active_sheet: Option<usize>) -> Vec<WorldSlot> {
        match active_sheet {
            Some(idx) => self
                .sheets
                .get(idx)
                .map_or_else(Vec::new, |s| s.world_slots(idx, origin)),
            None => self
                .sheets
                .iter()
                .enumerate()
                .flat_map(|(i, s)| s.world_slots(i, origin))
                .collect(),
        }
    }

    /// Finds where members on *other* sheets intersect `sheet_idx`'s plane (within a sheet
    /// thickness margin), returned as 2D [`CrossRef`]s on `sheet_idx`. The tick sits at the
    /// crossing — or, for a member ending just short of the plane, at its nearest tip (the
    /// crossing parameter clamped to the segment, never the projected midpoint: decimetres
    /// off for a diagonal) — and its box is the member's cross-section footprint on the
    /// target plane: its width axis (in its own sheet, across its length) and its thickness
    /// axis (its sheet normal), projected onto the target's `(u, v)` axes. Degenerate and
    /// non-finite members tick nothing.
    pub fn cross_references(&self, sheet_idx: usize) -> Vec<CrossRef> {
        let Some(target) = self.sheets.get(sheet_idx) else {
            return Vec::new();
        };
        if !target.offset.is_finite() {
            return Vec::new();
        }
        let (tu, tv, _) = target.plane.basis();
        let mut refs = Vec::new();
        for (i, other) in self.sheets.iter().enumerate() {
            if i == sheet_idx || !other.offset.is_finite() {
                continue;
            }
            let (_, _, normal) = other.plane.basis();
            for m in &other.members {
                if !m.start.iter().chain(&m.end).all(|v| v.is_finite())
                    || !m.width.is_finite()
                    || !m.thickness.is_finite()
                {
                    continue;
                }
                let len = m.length();
                if !len.is_finite() || len < 1e-4 {
                    continue;
                }
                let a = other.to_local(m.start[0], m.start[1]);
                let b = other.to_local(m.end[0], m.end[1]);
                let (pa, da) = target.plane.project(a, target.offset);
                let (pb, db) = target.plane.project(b, target.offset);
                let margin = 0.5 * m.width.abs().max(m.thickness.abs()).max(0.02);
                if (da < -margin && db < -margin) || (da > margin && db > margin) {
                    continue;
                }
                let t = if (da - db).abs() > 1e-9 {
                    // Crossing parameter clamped to the segment: past the far tip for a
                    // near miss on one side, before the near tip on the other — both
                    // clamp to the tip nearest the plane.
                    (da / (da - db)).clamp(0.0, 1.0)
                } else if da.abs() <= db.abs() {
                    0.0
                } else {
                    1.0
                };
                let hit = [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
                // Cross-section axes in assembly local space: across the drawn length in
                // the member's sheet, and out of that sheet. Their extents on the target
                // plane are the tick box.
                let along = (b - a) / len;
                let across = normal.cross(along).normalize();
                let half_w = 0.5 * m.width.abs().max(0.04);
                let half_t = 0.5 * m.thickness.abs().max(0.04);
                let extent =
                    |axis: DVec3| half_w * across.dot(axis).abs() + half_t * normal.dot(axis).abs();
                refs.push(CrossRef {
                    at: hit,
                    half_u: extent(tu),
                    half_v: extent(tv),
                    sheet_name: other.name.clone(),
                });
            }
        }
        refs
    }
}
