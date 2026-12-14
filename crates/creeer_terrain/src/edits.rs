//! Terrain edits: digging and filling, stored as deltas against the seeded generator.
//!
//! An edit is a brush (sphere or capsule) that either digs (air inside the brush) or fills
//! (a chosen rock inside). Edits are kept as an ordered log and applied on top of the
//! generated density with CSG: dig `d = max(d, −b)`, fill `d = min(d, b)`, where `b` is the
//! brush's signed distance (negative inside). This works at every level of detail, needs a
//! few dozen bytes per edit, and later edits override earlier ones (ADR-0006).
//!
//! The max and min are smooth (G1.3c, ADR-0006 amended): where an edit meets the ground, a
//! dug rim is rounded off and a fill meets the ground in a fillet, over [`ROUND_CELLS`] cells
//! of the grid that draws it. A crease between them, sharp, came out of the one-vertex-a-cell
//! mesher as a zigzag of cell-sized facets (`docs/art-style.md` pillar 9). Physics reads the
//! finest grid's field, so what is drawn up close is what is touched.
//!
//! A brush smaller than half a cell cannot be resolved by a chunk and would alias into a
//! cell-sized bubble, so coarse chunks leave such brushes out ([`Edits::affecting`]).

use creeer_math::glam::{DVec3, IVec3};
use std::collections::HashMap;

pub use crate::edits_codec::{EditsError, FORMAT_VERSION};

/// The largest brush radius (m) an edit log may name: what a tool makes (the server's
/// command check uses this same constant, so a decoded log and a command agree).
pub const MAX_BRUSH_RADIUS: f64 = 10.0;
/// The longest capsule axis (m) an edit log may name (see [`MAX_BRUSH_RADIUS`]).
pub const MAX_TUNNEL_LENGTH: f64 = 60.0;

/// The shape of an edit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush {
    /// A ball.
    Sphere {
        /// Centre (m, planet-centred).
        center: DVec3,
        /// Radius (m).
        radius: f64,
    },
    /// A segment with a radius (tunnels).
    Capsule {
        /// One end of the axis (m).
        a: DVec3,
        /// The other end (m).
        b: DVec3,
        /// Radius (m).
        radius: f64,
    },
}

impl Brush {
    /// Signed distance from `p` to the brush surface (negative inside).
    pub fn distance(&self, p: DVec3) -> f64 {
        match *self {
            Self::Sphere { center, radius } => (p - center).length() - radius,
            Self::Capsule { a, b, radius } => {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-30)).clamp(0.0, 1.0);
                (p - (a + ab * t)).length() - radius
            }
        }
    }

    /// Gradient of [`Brush::distance`] at `p` (unit length; away from the axis).
    pub fn gradient(&self, p: DVec3) -> DVec3 {
        let axis = match *self {
            Self::Sphere { center, .. } => center,
            Self::Capsule { a, b, .. } => {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-30)).clamp(0.0, 1.0);
                a + ab * t
            }
        };
        (p - axis).normalize_or(DVec3::Y)
    }

    /// Radius of the brush (m).
    pub fn radius(&self) -> f64 {
        match *self {
            Self::Sphere { radius, .. } | Self::Capsule { radius, .. } => radius,
        }
    }

    /// Axis-aligned bounds (m).
    pub fn bounds(&self) -> (DVec3, DVec3) {
        match *self {
            Self::Sphere { center, radius } => (center - radius, center + radius),
            Self::Capsule { a, b, radius } => (a.min(b) - radius, a.max(b) + radius),
        }
    }

    /// Volume (m³).
    pub fn volume(&self) -> f64 {
        let r = self.radius();
        let ball = 4.0 / 3.0 * std::f64::consts::PI * r * r * r;
        match *self {
            Self::Sphere { .. } => ball,
            Self::Capsule { a, b, .. } => ball + std::f64::consts::PI * r * r * (b - a).length(),
        }
    }
}

/// One edit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    /// Remove all material inside the brush.
    Dig(Brush),
    /// Fill the brush with a rock (material id).
    Fill(Brush, u16),
}

impl Edit {
    /// Its brush.
    pub fn brush(&self) -> &Brush {
        match self {
            Self::Dig(b) | Self::Fill(b, _) => b,
        }
    }

    /// Applies the edit to a density value at `p`, rounded over `round` metres where it meets
    /// the surface ([`round`]); a brush smaller than the finest grid's round is rounded over
    /// its own radius at most (G1.5: a hand-dug pit is not rounded wider than itself).
    pub fn apply(&self, p: DVec3, density: f64, round: f64) -> f64 {
        let round = self.round(round);
        match self {
            Self::Dig(b) => smooth_max(density, -b.distance(p), round),
            Self::Fill(b, _) => smooth_min(density, b.distance(p), round),
        }
    }

    /// The width (m) this edit is rounded over where the grid's round is `round` ([`Self::apply`]).
    pub fn round(&self, round: f64) -> f64 {
        let r = self.brush().radius();
        if r < ROUND_CELLS * FINEST_CELL {
            round.min(r)
        } else {
            round
        }
    }
}

/// The rounds where edits meet the ground span this many cells of the grid that draws them: a
/// round narrower than about two cells shows the cells' zigzag, and over two cells a rim on
/// the 12.5 cm level still folded 62°, over three 47° at most (G2.9).
pub const ROUND_CELLS: f64 = 3.0;
/// The finest grid's cell (m): the field physics reads ([`Edits::density`]).
pub const FINEST_CELL: f64 = 0.125;

/// The width (m) of the rounds where edits meet the ground, on a grid of `cell` metres.
pub fn round(cell: f64) -> f64 {
    ROUND_CELLS * cell
}

/// `min(a, b)`, rounded where the two are within `k` of each other: at most `k/4` below it,
/// equal to it elsewhere (Quilez's polynomial smooth minimum).
pub fn smooth_min(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - 0.25 * k * h * h
}

/// `max(a, b)`, rounded as [`smooth_min`].
pub fn smooth_max(a: f64, b: f64, k: f64) -> f64 {
    -smooth_min(-a, -b, k)
}

/// Edge of the cells of the spatial index (m).
pub(crate) const INDEX_CELL: f64 = 16.0;
/// How far around its brush an edit is indexed (m): its round on the finest grid, and beyond
/// that rock just outside a dug brush has a density set by the brush (its distance to the dug
/// wall), not by the generator, and contact queries there must see the edit; penetrations
/// deeper than 2 m do not occur.
pub(crate) const INDEX_MARGIN: f64 = ROUND_CELLS * FINEST_CELL + 2.0;
/// An edit listed in more index cells than this is kept on the always-scanned `wide` list
/// instead of enumerating its cells, so indexing a brush can never take time (or memory)
/// growing without bound in the brush's span. A tool's largest brush (10 m radius, 60 m
/// tunnel) spans a few hundred cells; this is far above that.
const MAX_INDEX_CELLS: f64 = 4096.0;

/// How many recent replacements the journal retains (see `journal`): an up-to-date client
/// asks every tick and is served from the journal's empty tail; past this window the
/// stamp scan answers instead, so retained memory stays bounded however long the session.
const JOURNAL_CAP: usize = 8192;

/// The ordered log of edits, with a spatial index for point queries. Queries live in
/// `edits_query.rs` (the 400-line limit); fields are `pub(crate)` for it.
#[derive(Clone, Debug, Default)]
pub struct Edits {
    pub(crate) log: Vec<Edit>,
    pub(crate) index: HashMap<IVec3, Vec<u32>>,
    /// Ids of edits spanning too many index cells to enumerate, in log order: every point
    /// query scans them (there are never more than a handful, and usually none).
    pub(crate) wide: Vec<u32>,
    /// When each edit was last replaced in its place (`replacements` sequence; 0: never),
    /// parallel to the log. Sized by the log, not by the number of replacements ever
    /// made, so a long digging session retains one stamp per edit however many blows
    /// landed (a queue of replacements grew a clone per blow, without bound).
    pub(crate) replaced_at: Vec<u64>,
    /// Replacements made so far: the sequence the stamps count in.
    pub(crate) replacements: u64,
    /// Recent replacements as (sequence, edit id), oldest first, capped at
    /// [`JOURNAL_CAP`]: lets `replaced_since` answer from the replacements made since
    /// the asker last looked instead of scanning every stamp it was already told about
    /// (audit M5c). Evicted prefixes fall back to the stamp scan above.
    pub(crate) journal: Vec<(u64, u32)>,
}

/// Whether `edit` is listed in the spatial index (its cell count is bounded), rather than
/// on the always-scanned wide list.
fn indexed(edit: &Edit) -> bool {
    let (lo, hi) = edit.brush().bounds();
    let span = (hi + INDEX_MARGIN - (lo - INDEX_MARGIN)) / INDEX_CELL + 1.0;
    let cells = span.x * span.y * span.z;
    cells.is_finite() && cells <= MAX_INDEX_CELLS
}

pub(crate) fn index_cell(p: DVec3) -> IVec3 {
    #[allow(clippy::cast_possible_truncation)] // planet-sized coordinates fit i32 cells
    let cell = (p / INDEX_CELL).floor().as_ivec3();
    cell
}

/// The index cells an edit is listed in.
fn index_cells(edit: &Edit) -> impl Iterator<Item = IVec3> {
    let (lo, hi) = edit.brush().bounds();
    let (lo, hi) = (index_cell(lo - INDEX_MARGIN), index_cell(hi + INDEX_MARGIN));
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
    })
}

impl Edits {
    /// Number of edits.
    pub fn len(&self) -> usize {
        self.log.len()
    }

    /// True if nothing was edited.
    pub fn is_empty(&self) -> bool {
        self.log.is_empty()
    }

    /// All edits in order.
    pub fn log(&self) -> &[Edit] {
        &self.log
    }

    /// Appends an edit.
    pub fn push(&mut self, edit: Edit) {
        let id = u32::try_from(self.log.len()).expect("fewer than 4 billion edits");
        if indexed(&edit) {
            for cell in index_cells(&edit) {
                self.index.entry(cell).or_default().push(id);
            }
        } else {
            self.wide.push(id);
        }
        self.replaced_at.push(0);
        self.log.push(edit);
    }

    /// Replaces edit `k` with `edit` in its place in the order (a dig spot's brush grown:
    /// G2.9; one brush a blow would put hundreds at a spot, each read at every point near it).
    pub fn replace(&mut self, k: usize, edit: Edit) {
        let id = u32::try_from(k).expect("fewer than 4 billion edits");
        if indexed(&self.log[k]) {
            for cell in index_cells(&self.log[k]) {
                if let Some(list) = self.index.get_mut(&cell)
                    && let Ok(i) = list.binary_search(&id)
                {
                    list.remove(i);
                }
            }
        } else if let Ok(i) = self.wide.binary_search(&id) {
            self.wide.remove(i);
        }
        if indexed(&edit) {
            for cell in index_cells(&edit) {
                let list = self.index.entry(cell).or_default();
                if let Err(i) = list.binary_search(&id) {
                    list.insert(i, id);
                }
            }
        } else if let Err(i) = self.wide.binary_search(&id) {
            self.wide.insert(i, id);
        }
        self.log[k] = edit;
        self.replacements += 1;
        self.replaced_at[k] = self.replacements;
        self.journal.push((self.replacements, id));
        if self.journal.len() > JOURNAL_CAP {
            let drop = self.journal.len() - JOURNAL_CAP / 2;
            self.journal.drain(..drop);
        }
    }
}
