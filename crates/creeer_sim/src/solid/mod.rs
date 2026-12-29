//! Compound-convex solid matter engine (ADR-0046). The object's current shape
//! is the truth (ARCHITECTURE.md §1.1, ADR-0057): untouched is [`Shape::Recipe`].

mod base;
mod body;
pub mod bonds;
mod bonds_load;
#[cfg(test)]
mod bonds_load_tests;
#[cfg(test)]
mod bonds_tests;
#[cfg(test)]
mod bonds_tests2;
mod bonds_tick;
mod cavity;
#[cfg(test)]
mod cavity_tests;
pub mod clip;
pub mod codec;
pub mod disc;
mod hole;
pub(crate) mod hulls;
#[cfg(test)]
mod kerf_beside_tests;
pub mod marks;
#[cfg(test)]
mod marks_tests;
pub mod ops;
pub(crate) mod ops_planes;
mod pared;
pub(crate) mod plastic;
#[cfg(test)]
mod regression_tests;
#[cfg(test)]
mod regression_tests_b;
#[cfg(test)]
mod regression_tests_c;
pub mod section;
mod settle;
#[cfg(test)]
mod shape_truth_tests;
pub mod shapes;
pub mod shaved;
mod shaved_edge;
mod shaved_settle;
mod spec_codec;
pub(crate) mod subtract;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "tests_contact.rs"]
mod tests_contact;
#[cfg(test)]
mod tests_hulls;
mod traced;
pub mod work;

pub use bonds::{BodyId, Bond, BondEnd, NodeId, SharedFace};
pub use bonds_load::{
    DragPoint, GRAVITY_M_S2, WeightedPoint, compound_load, hinge_utilisation, junction_utilisation,
};
pub use bonds_tick::Severance;
pub use cavity::cavity_is_open;
pub use clip::{ConvexCell, ConvexFace, FaceSurface, MIN_CELL_VOL};
pub use marks::{MARK_CHALK, MARK_COAL, MARK_LINE, MARK_PRICK, MARK_SMUDGE, MAX_MARKS, Mark};
pub use ops::CutResult;
pub use section::CrossSection;
pub use shaved::{MAX_SHAVED, Shaved};
pub use shaved_edge::Felt;
pub use work::{Contact, WorkOutcome, apply_contact, apply_contact_hot, head_wear};

use base::build_base_cells;
use creeer_math::glam::DVec3;

/// Hard physics collision-hull budget per solid; excess cells merge by minimal bloat.
pub const MAX_PHYSICS_HULLS: usize = 8;
/// Soft visual cell cap: past it, coplanar adjacent convex pairs coalesce.
pub const MAX_VISUAL_CELLS: usize = 48;
/// Generator version on every `CurvedStem` recipe; bumping needs a new save fixture (§3).
pub const STEM_GEN: u32 = 1;
/// Polygon sides of a promoted round stem (the one value, sim-owned):
/// rings are area-exact at any count (H8), so this buys silhouette only.
pub const STEM_SIDES: u8 = 20;

/// One ring along a curved/tapered stem base (`SolidBase::CurvedStem`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StemRing {
    pub center: DVec3,
    pub radius: f64,
}

/// Serializable starting geometry of a [`SolidBody`].
#[derive(Clone, Debug, PartialEq)]
pub enum SolidBase {
    /// Axis-aligned block centered at origin with half-extents `half`.
    Box { half: DVec3, surface: FaceSurface },
    /// Stacked sheared frustums along `rings` (at least 2 rings, strictly increasing `center.z`).
    /// Preserves curved/leaned tree trunks exactly with zero straightening.
    CurvedStem {
        rings: Vec<StemRing>,
        sides: u8,
        bark: bool,
        /// Tree-generator version that grew `rings` ([`STEM_GEN`]; raw
        /// identifier as `gen` is reserved in edition 2024).
        r#gen: u32,
    },
    /// Faceted rock/stone lump: the ellipsoid of half-extents `half`, at
    /// that ellipsoid's exact volume (`shapes::cell_lump`).
    Lump { half: DVec3, surface: FaceSurface },
}

/// Oriented rectangular patch of a [`SolidCut::Plane`] kerf: centre and two
/// unit in-plane axes with half-extents (m); the clip rebuilds `across`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneExtent {
    pub center: DVec3,
    pub along: DVec3,
    pub half_along: f64,
    pub across: DVec3,
    pub half_across: f64,
}

/// One deterministic geometric change to a [`SolidBody`], carried as a
/// message and applied by [`SolidBody::apply`] identically everywhere.
#[derive(Clone, Debug, PartialEq)]
pub enum SolidCut {
    /// V-shaped wedge carved into the solid from `point` along `into` (axe / adze / chisel).
    Wedge {
        point: DVec3,
        into: DVec3,
        edge: DVec3,
        depth: f64,
        half_angle: f64,
        half_width: f64,
        surface: FaceSurface,
    },
    /// Planar kerf slab of thickness `kerf` centered on `(point, normal)`. If `extent` is `Some`,
    /// bounded to the oriented rectangle of `half_along` by `half_across` around `extent.center`
    /// (partial kerf / hew, axes in the cut plane); `None` is an infinite plane (direct
    /// full cuts only — tool plans always bound their patch, M1).
    Plane {
        point: DVec3,
        normal: DVec3,
        kerf: f64,
        extent: Option<PlaneExtent>,
        surface: FaceSurface,
    },
    /// A slab as [`Self::Plane`], of a blade in the kerf it goes on with (`subtract::slab`).
    Kerf {
        point: DVec3,
        normal: DVec3,
        kerf: f64,
        extent: PlaneExtent,
        surface: FaceSurface,
    },
    /// Local bark peeling within `radius` of `point`, shaving `depth` m off `Bark` faces.
    Peel {
        point: DVec3,
        radius: f64,
        depth: f64,
    },
    /// N-sided cylindrical bore punched from `point` along `axis` for `depth` m.
    Bore {
        point: DVec3,
        axis: DVec3,
        radius: f64,
        depth: f64,
        sides: u8,
        surface: FaceSurface,
    },
    /// Severs the bond between cells `a` and `b` (sorted pair, either order
    /// accepted): no material moves; the pair derives `damage = 1` until
    /// the next geometric cut or until the caller commits the split.
    Sever { a: u16, b: u16 },
}

/// A cut message arrived whose revision does not follow the receiver's:
/// the receiver must take the whole current shape instead (rule e).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RevisionGap {
    /// The revision the message expected to follow.
    pub expected: u32,
    /// The receiver's current revision.
    pub found: u32,
}

/// Exact raycast hit on a [`SolidBody`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidHit {
    pub distance: f64,
    pub point: DVec3,
    pub normal: DVec3,
    pub surface: FaceSurface,
    pub cell: usize,
}

/// The physical thing as it is now (§1.1): untouched is its recipe (cells on
/// demand); the first change turns it into current cells, faces tagged.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Recipe(SolidBase),
    Cells(std::sync::Arc<[ConvexCell]>),
}

/// A compound-convex physical solid in body-local coordinates.
#[derive(Clone, Debug)]
pub struct SolidBody {
    pub shape: Shape,
    pub material: String,
    pub density: f64,
    /// Unit fiber/grain direction in body-local frame (`None` for isotropic rock/metal).
    pub grain: Option<DVec3>,
    /// The stem's pith axis (body-local points per `CurvedStem` ring): carried through
    /// every cut/translate/sever (fragments keep it, shifted by their recenter — both
    /// sides of a cut ring about the same axis). Encoded in the spec (§1.1 rule f).
    pub pith: Vec<DVec3>,
    /// Incremented on every changing cut, so a receiver can tell whether a
    /// [`SolidCut`] message follows what it holds (see `apply_message`).
    pub revision: u32,
    /// Stored external bonds (§1.3), carried in the spec/save; empty until W3-7/9/14.
    pub external: Vec<Bond>,
    /// Temperature, moisture and char state (G3.2 step 1): part of the spec,
    /// so it survives saves and replicates; fractions are intensive, so cuts
    /// and severs keep them on what remains (see `heat_state`).
    pub heat: crate::heat_state::SolidHeat,
    /// Marks laid on its faces (body-local, §3.3): matter-data carried in
    /// the spec (save v32+), translated with the cells, pruned with the
    /// cells under them by every cut.
    pub marks: Vec<Mark>,
    /// Where shavings were taken off its faces (ADR-0130), as `marks` are kept (save v40+).
    pub shaved: Vec<Shaved>,
    /// Alloy constituent fractions (pool constituent names by mass share)
    /// for a solid born from a frozen pool (G3.2 S6, save v33+): empty for
    /// every single-material solid, whose law stays its material row's.
    /// With `cooling_rate_k_s` and `density` (porosity) this is all a born
    /// casting's synthesised law needs — recomputed, never stored twice.
    pub alloy: Vec<(String, f64)>,
    /// Cooling rate (K/s) through the freezing range recorded when this
    /// solid froze (0: not a casting, or unrecorded). DAS/grain/strength
    /// synthesis reads it; see `items/casting.rs`.
    pub cooling_rate_k_s: f64,
    /// Uncut material's origin in current body-local coordinates (m); shifts with
    /// `translate_cells` so procedural wood grain never slides on recenter.
    pub grain_origin: DVec3,
    /// Parent timber's deterministic appearance seed (`0`: derive from entity id).
    pub paint_seed: u32,
    /// Transient severed pairs (`SolidCut::Sever`): excluded from spec, cleared by cuts.
    pub(super) severed: std::collections::BTreeSet<(u16, u16)>,
    /// Droppable derived cache (rule d): a recipe's cells, keyed by revision.
    /// Never truth — rebuilt on demand, excluded from equality.
    cache: std::cell::RefCell<Option<(u32, std::sync::Arc<[ConvexCell]>)>>,
    /// Droppable derived cache (rule d): the physics-hull derivation for
    /// one exact cell slice (`solid/hulls.rs`). Never truth — rebuilt on
    /// demand, excluded from equality, dropped by `drop_cache`.
    hull_cache: std::cell::RefCell<Option<hulls::HullCache>>,
}

impl PartialEq for SolidBody {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape
            && self.material == other.material
            && self.density == other.density
            && self.grain == other.grain
            && self.pith == other.pith
            && self.revision == other.revision
            && self.external == other.external
            && self.heat == other.heat
            && self.marks == other.marks
            && self.shaved == other.shaved
            && self.alloy == other.alloy
            && self.cooling_rate_k_s == other.cooling_rate_k_s
            && self.grain_origin == other.grain_origin
            && self.paint_seed == other.paint_seed
    }
}

impl SolidBody {
    /// Builds a fresh solid from `base`, material name, `density` (kg/m³), and optional `grain`.
    /// The solid is born as its recipe; its cells are derived on demand.
    pub fn from_base(
        base: SolidBase,
        material: impl Into<String>,
        density: f64,
        grain: Option<DVec3>,
    ) -> Self {
        // A stem's pith starts on its ring centres; the builder that grew the stem may
        // overwrite it with the grown pith points (lean eccentricity included).
        let pith = match &base {
            SolidBase::CurvedStem { rings, .. } => rings.iter().map(|r| r.center).collect(),
            _ => Vec::new(),
        };
        Self {
            shape: Shape::Recipe(base),
            material: material.into(),
            density,
            grain: norm_grain(grain),
            pith,
            revision: 1,
            external: Vec::new(),
            heat: crate::heat_state::SolidHeat::cold(),
            marks: Vec::new(),
            shaved: Vec::new(),
            alloy: Vec::new(),
            cooling_rate_k_s: 0.0,
            grain_origin: DVec3::ZERO,
            paint_seed: 0,
            severed: std::collections::BTreeSet::new(),
            cache: std::cell::RefCell::new(None),
            hull_cache: std::cell::RefCell::new(None),
        }
    }

    /// Builds a solid that already *is* its cells: a severed fragment (rule
    /// b) or a decoded shape.
    pub fn from_cells(
        cells: Vec<ConvexCell>,
        material: impl Into<String>,
        density: f64,
        grain: Option<DVec3>,
    ) -> Self {
        Self {
            shape: Shape::Cells(cells.into()),
            material: material.into(),
            density,
            grain: norm_grain(grain),
            pith: Vec::new(),
            revision: 1,
            external: Vec::new(),
            heat: crate::heat_state::SolidHeat::cold(),
            marks: Vec::new(),
            shaved: Vec::new(),
            alloy: Vec::new(),
            cooling_rate_k_s: 0.0,
            grain_origin: DVec3::ZERO,
            paint_seed: 0,
            severed: std::collections::BTreeSet::new(),
            cache: std::cell::RefCell::new(None),
            hull_cache: std::cell::RefCell::new(None),
        }
    }

    /// This solid's cells now (shared, cheap to hand out): stored cells, or
    /// a recipe's cells from the droppable per-revision cache (rule d),
    /// built once and dropped when far (`drop_cache`).
    pub fn cells(&self) -> std::sync::Arc<[ConvexCell]> {
        match &self.shape {
            Shape::Cells(cells) => cells.clone(),
            Shape::Recipe(base) => {
                if let Some((rev, cached)) = &*self.cache.borrow()
                    && *rev == self.revision
                {
                    return cached.clone();
                }
                let built: std::sync::Arc<[ConvexCell]> = build_base_cells(base).into();
                *self.cache.borrow_mut() = Some((self.revision, built.clone()));
                built
            }
        }
    }

    /// Drops the derived caches (rule d: droppable when far): the recipe
    /// cells and the physics-hull derivation alike.
    pub fn drop_cache(&mut self) {
        *self.cache.borrow_mut() = None;
        *self.hull_cache.borrow_mut() = None;
    }

    /// Turns a recipe into its cells in place (the first change does this).
    fn materialize(&mut self) {
        if let Shape::Recipe(base) = &self.shape {
            let cells = build_base_cells(base);
            self.shape = Shape::Cells(cells.into());
            *self.cache.borrow_mut() = None;
        }
    }

    /// Whether this solid is still its untouched recipe.
    pub fn is_recipe(&self) -> bool {
        matches!(self.shape, Shape::Recipe(_))
    }

    /// Total volume across all cells (m³).
    pub fn volume(&self) -> f64 {
        self.cells().iter().map(|c| c.volume).sum()
    }

    /// Total mass (kg).
    pub fn mass(&self) -> f64 {
        self.volume() * self.density
    }
}

fn norm_grain(grain: Option<DVec3>) -> Option<DVec3> {
    grain
        .map(DVec3::normalize_or_zero)
        .filter(|g| *g != DVec3::ZERO)
}
#[cfg(test)]
#[path = "bore_tests.rs"]
mod bore_tests;
