//! Compound-convex solid matter engine (ADR-0046). The object's current shape
//! is the truth (ARCHITECTURE.md §1.1, ADR-0057): untouched is [`Shape::Recipe`].

pub mod clip;
pub mod codec;
pub(crate) mod hulls;
pub mod ops;
pub(crate) mod plastic;
#[cfg(test)]
mod regression_tests;
#[cfg(test)]
mod regression_tests_b;
#[cfg(test)]
mod regression_tests_c;
pub mod section;
#[cfg(test)]
mod shape_truth_tests;
pub mod shapes;
pub(crate) mod subtract;
#[cfg(test)]
mod tests;
pub mod work;

pub use clip::{ConvexCell, ConvexFace, FaceSurface, MIN_CELL_VOL};
pub use ops::CutResult;
pub use section::CrossSection;
pub use work::{WorkKind, WorkPlan, WorkTool, plan_cut};

use creeer_math::glam::{DMat3, DVec3};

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
    /// Faceted 14-face rock/stone lump inscribed in `half`.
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

/// The physical thing as it is now (ARCHITECTURE.md §1.1): an untouched
/// thing is its recipe (cells built on demand); the first change turns it
/// into its current cells, each face tagged with its surface.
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
    /// The stem's pith axis in body-local coordinates (m): one point per `CurvedStem` ring,
    /// index-aligned with the recipe rings, carried with the body through every changing
    /// cut, translate and sever (fragments keep their parent's points, shifted by their own
    /// recenter — the world pith of a cut face is the same on both sides of the cut; client
    /// and server apply the same cuts, so the axis follows on both). Empty for non-stem
    /// shapes. Part of the truth, encoded in the spec; no mass, collision or cutting law
    /// reads it — the renderer centres end-grain rings on it (CutWood and Split faces,
    /// ARCHITECTURE.md §1.1 rule f).
    pub pith: Vec<DVec3>,
    /// Incremented on every changing cut, so a receiver can tell whether a
    /// [`SolidCut`] message follows what it holds (see `apply_message`).
    pub revision: u32,
    /// Droppable derived cache (rule d): a recipe's cells, keyed by the
    /// revision they were built at. Never truth — rebuilt on demand,
    /// excluded from equality, dropped on materialise or `drop_cache`.
    cache: std::cell::RefCell<Option<(u32, std::sync::Arc<[ConvexCell]>)>>,
}

impl PartialEq for SolidBody {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape
            && self.material == other.material
            && self.density == other.density
            && self.grain == other.grain
            && self.pith == other.pith
            && self.revision == other.revision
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
            cache: std::cell::RefCell::new(None),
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
            cache: std::cell::RefCell::new(None),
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

    /// Drops the derived recipe-cells cache (rule d: droppable when far).
    pub fn drop_cache(&mut self) {
        *self.cache.borrow_mut() = None;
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

    /// Overall bounding box `(min, max)` in body-local coordinates.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let cells = self.cells();
        let first = cells.first()?.bounds;
        Some(cells.iter().skip(1).fold(first, |(lo, hi), c| {
            (lo.min(c.bounds.0), hi.max(c.bounds.1))
        }))
    }

    /// Exact `(mass, centroid, inertia_about_centroid)` in body-local coordinates.
    pub fn mass_properties(&self) -> (f64, DVec3, DMat3) {
        let cells = self.cells();
        let vol: f64 = cells.iter().map(|c| c.volume).sum();
        if vol <= 0.0 {
            return (0.0, DVec3::ZERO, DMat3::ZERO);
        }
        let centroid = cells.iter().map(|c| c.centroid * c.volume).sum::<DVec3>() / vol;
        let inertia = cells.iter().fold(DMat3::ZERO, |acc, c| {
            acc + c.inertia_about(self.density, centroid)
        });
        (vol * self.density, centroid, inertia)
    }

    /// Exact fraction of exterior surface area that is still `FaceSurface::Bark` (`0..=1`).
    pub fn bark_fraction(&self) -> f64 {
        let (mut bark, mut total) = (0.0, 0.0);
        for c in self.cells().iter() {
            for (i, f) in c.faces.iter().enumerate() {
                let a = c.face_area(i);
                total += a;
                if f.surface == FaceSurface::Bark {
                    bark += a;
                }
            }
        }
        if total > 0.0 { bark / total } else { 0.0 }
    }

    /// Exact raycast against every convex cell in body-local coordinates.
    pub fn raycast(&self, origin: DVec3, dir: DVec3, max_t: f64) -> Option<SolidHit> {
        let mut best: Option<SolidHit> = None;
        let mut limit = max_t;
        for (idx, cell) in self.cells().iter().enumerate() {
            if let Some((t, normal, surface)) = cell.raycast(origin, dir, limit) {
                limit = t;
                best = Some(SolidHit {
                    distance: t,
                    point: origin + dir * t,
                    normal,
                    surface,
                    cell: idx,
                });
            }
        }
        best
    }

    /// Shifts every cell by `delta` (m); part of a commit, not a message:
    /// it does not bump `revision`. The caller owns the pose compensation.
    pub fn translate_cells(&mut self, delta: DVec3) {
        // The pith axis rides every translate (recenter included): it stays on its stem.
        for p in &mut self.pith {
            *p += delta;
        }
        self.materialize();
        let Shape::Cells(rc) = &self.shape else {
            return;
        };
        let mut work: Vec<ConvexCell> = rc.to_vec();
        for c in &mut work {
            for v in &mut c.vertices {
                *v += delta;
            }
            for f in &mut c.faces {
                f.offset += f.normal.dot(delta);
            }
            c.centroid += delta;
            c.bounds = (c.bounds.0 + delta, c.bounds.1 + delta);
        }
        self.shape = Shape::Cells(work.into());
    }

    /// Shifts all cells by `-centroid`, returning it (m) for the caller's
    /// pose compensation. Deterministic from the cells alone.
    pub fn recenter(&mut self) -> DVec3 {
        let (_, centroid, _) = self.mass_properties();
        if centroid.length_squared() < 1e-16 {
            return DVec3::ZERO;
        }
        self.translate_cells(-centroid);
        centroid
    }
}

fn norm_grain(grain: Option<DVec3>) -> Option<DVec3> {
    grain
        .map(DVec3::normalize_or_zero)
        .filter(|g| *g != DVec3::ZERO)
}

fn build_base_cells(base: &SolidBase) -> Vec<ConvexCell> {
    match base {
        SolidBase::Box { half, surface } => shapes::cell_box(DVec3::ZERO, *half, *surface)
            .into_iter()
            .collect(),
        SolidBase::CurvedStem {
            rings, sides, bark, ..
        } => rings
            .windows(2)
            .filter_map(|w| {
                shapes::cell_frustum(
                    w[0].center,
                    w[0].radius,
                    w[1].center,
                    w[1].radius,
                    *sides,
                    *bark,
                )
            })
            .collect(),
        SolidBase::Lump { half, surface } => {
            shapes::cell_lump(*half, *surface).into_iter().collect()
        }
    }
}
