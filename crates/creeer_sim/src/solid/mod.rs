//! Compound-convex solid matter engine (`docs/adr/0046-unified-solid-interactions.md`, Option B).
//!
//! Any workable solid (standing tree trunk section, felled log, beam, plank, stone, workpiece)
//! is a union of pairwise-disjoint [`ConvexCell`]s constructed from a compact [`SolidBase`] plus
//! a deterministic replay log of [`SolidCut`]s.
//!
//! - Exact `f64` half-space clipping (`clip.rs`) preserves flat faces, sharp kerfs, and mass.
//! - Cutting operations (`ops.rs`) subtract convex wedges, planar kerfs, bore prisms, or peel bark.
//! - Topology & structural section (`section.rs`) split severed pieces into independent bodies and
//!   compute exact Eurocode-5 bending/compression cross-sections (`σ = M/W`).
//! - Physics collision exports strictly obey [`MAX_PHYSICS_HULLS`] so contact solving stays fast.

pub mod clip;
pub mod codec;
pub mod ops;
pub(crate) mod plastic;
#[cfg(test)]
mod regression_tests;
#[cfg(test)]
mod regression_tests_b;
pub mod section;
pub mod shapes;
pub(crate) mod subtract;
#[cfg(test)]
mod tests;
pub mod work;

pub use clip::{ConvexCell, ConvexFace, FaceSurface, MIN_CELL_VOL};
pub use ops::CutResult;
pub use section::CrossSection;
pub use work::{WorkKind, WorkMaterial, WorkPlan, WorkTool, plan_cut};

use creeer_math::glam::{DMat3, DVec3};
use creeer_physics::world::hull::Hull;

/// Hard physics collision-hull budget per solid body. Visual faces stay exact; excess cells are
/// merged pairwise by minimal volume bloat when building physics hulls.
pub const MAX_PHYSICS_HULLS: usize = 8;

/// Soft visual cell cap: if repeated overlapping edits exceed this, coplanar adjacent convex
/// pairs are coalesced without altering the outer shape.
pub const MAX_VISUAL_CELLS: usize = 48;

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
    },
    /// Faceted 14-face rock/stone lump inscribed in `half`.
    Lump { half: DVec3, surface: FaceSurface },
}

/// Oriented rectangular patch of a [`SolidCut::Plane`] kerf: centre and
/// two unit in-plane axes with their half-extents (m). The axes are
/// perpendicular to the cut normal and to each other; `across` is
/// carried for clarity but the clip rebuilds it as `normal x along`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneExtent {
    pub center: DVec3,
    pub along: DVec3,
    pub half_along: f64,
    pub across: DVec3,
    pub half_across: f64,
}

/// One deterministic geometric edit recorded on a [`SolidBody`].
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
    /// Keeps only the face-connected component containing the cell nearest to `point`.
    KeepComponent { point: DVec3 },
    /// Translates all cells by `delta` (e.g. re-centering a split fragment on its centroid).
    Translate { delta: DVec3 },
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

/// A compound-convex physical solid in body-local coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct SolidBody {
    pub base: SolidBase,
    pub cuts: Vec<SolidCut>,
    pub cells: Vec<ConvexCell>,
    pub material: String,
    pub density: f64,
    /// Unit fiber/grain direction in body-local frame (`None` for isotropic rock/metal).
    pub grain: Option<DVec3>,
    /// The stem's pith axis in body-local coordinates (m): one point per `CurvedStem` ring,
    /// index-aligned with the base rings, carried with the body through every translate and
    /// sever (fragments keep their parent's points, shifted by their own recenter — the
    /// world pith of a cut face is the same on both sides of the cut). Empty for non-stem
    /// bases. Presentation data only: no mass, collision or cutting law reads it; the
    /// renderer centres end-grain rings on it. (A `FaceSurface::CutWood` face's stem-local
    /// frame, ARCHITECTURE.md §1.1 rule f; `agent/w3-shape-truth` adds Split/Knapped face
    /// tags in parallel — this field is the pith they will share.)
    pub pith: Vec<DVec3>,
    /// Incremented on every geometric mutation to trigger client mesh rebuilds.
    pub revision: u32,
}

impl SolidBody {
    /// Builds a fresh solid from `base`, material name, `density` (kg/m³), and optional `grain`.
    pub fn from_base(
        base: SolidBase,
        material: impl Into<String>,
        density: f64,
        grain: Option<DVec3>,
    ) -> Self {
        let cells = build_base_cells(&base);
        // A stem's pith starts on its ring centres; the builder that grew the stem may
        // overwrite it with the grown pith points (lean eccentricity included).
        let pith = match &base {
            SolidBase::CurvedStem { rings, .. } => rings.iter().map(|r| r.center).collect(),
            _ => Vec::new(),
        };
        Self {
            base,
            cuts: Vec::new(),
            cells,
            material: material.into(),
            density,
            grain: grain
                .map(DVec3::normalize_or_zero)
                .filter(|g| *g != DVec3::ZERO),
            pith,
            revision: 1,
        }
    }

    /// Reconstructs a solid deterministically by replaying `cuts` onto `base`.
    pub fn replay(
        base: SolidBase,
        cuts: Vec<SolidCut>,
        material: impl Into<String>,
        density: f64,
        grain: Option<DVec3>,
    ) -> Self {
        let mut solid = Self::from_base(base, material, density, grain);
        for cut in cuts {
            solid.apply(cut);
        }
        solid
    }

    /// Total volume across all cells (m³).
    pub fn volume(&self) -> f64 {
        self.cells.iter().map(|c| c.volume).sum()
    }

    /// Total mass (kg).
    pub fn mass(&self) -> f64 {
        self.volume() * self.density
    }

    /// Overall bounding box `(min, max)` in body-local coordinates.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let first = self.cells.first()?.bounds;
        Some(self.cells.iter().skip(1).fold(first, |(lo, hi), c| {
            (lo.min(c.bounds.0), hi.max(c.bounds.1))
        }))
    }

    /// Exact `(mass, centroid, inertia_about_centroid)` in body-local coordinates.
    pub fn mass_properties(&self) -> (f64, DVec3, DMat3) {
        let vol = self.volume();
        if vol <= 0.0 {
            return (0.0, DVec3::ZERO, DMat3::ZERO);
        }
        let centroid = self
            .cells
            .iter()
            .map(|c| c.centroid * c.volume)
            .sum::<DVec3>()
            / vol;
        let inertia = self.cells.iter().fold(DMat3::ZERO, |acc, c| {
            acc + c.inertia_about(self.density, centroid)
        });
        (vol * self.density, centroid, inertia)
    }

    /// Exact fraction of exterior surface area that is still `FaceSurface::Bark` (`0..=1`).
    pub fn bark_fraction(&self) -> f64 {
        let (mut bark, mut total) = (0.0, 0.0);
        for c in &self.cells {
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
        for (idx, cell) in self.cells.iter().enumerate() {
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

    /// Builds physics collision hulls relative to `about`, strictly obeying [`MAX_PHYSICS_HULLS`].
    pub fn physics_hulls(&self, about: DVec3) -> Vec<Hull> {
        if self.cells.is_empty() {
            return Vec::new();
        }
        if self.cells.len() <= MAX_PHYSICS_HULLS {
            return self
                .cells
                .iter()
                .filter_map(|c| {
                    let (hull, centroid) = Hull::new(&c.vertices).ok()?;
                    Some(hull.about(about - centroid))
                })
                .collect();
        }
        // Greedy pairwise convex merge minimizing volume bloat until within budget.
        let mut groups: Vec<(Vec<DVec3>, f64)> = self
            .cells
            .iter()
            .map(|c| (c.vertices.clone(), c.volume))
            .collect();
        while groups.len() > MAX_PHYSICS_HULLS {
            let mut best_pair = (0usize, 1usize);
            let mut best_bloat = f64::INFINITY;
            for i in 0..groups.len() {
                for j in (i + 1)..groups.len() {
                    let combined_vol = merged_box_volume(&groups[i].0, &groups[j].0);
                    let bloat = combined_vol - (groups[i].1 + groups[j].1);
                    if bloat < best_bloat {
                        best_bloat = bloat;
                        best_pair = (i, j);
                    }
                }
            }
            let (a, b) = best_pair;
            let (mut verts_b, vol_b) = groups.remove(b);
            groups[a].0.append(&mut verts_b);
            groups[a].1 += vol_b;
        }
        groups
            .into_iter()
            .filter_map(|(pts, _)| {
                let (hull, centroid) = Hull::new(&pts).ok()?;
                Some(hull.about(about - centroid))
            })
            .collect()
    }

    /// Shifts all cell coordinates by `-centroid` and records `SolidCut::Translate` so replay
    /// stays bit-identical.
    pub fn recenter(&mut self) -> DVec3 {
        let (_, centroid, _) = self.mass_properties();
        if centroid.length_squared() < 1e-16 {
            return DVec3::ZERO;
        }
        self.apply(SolidCut::Translate { delta: -centroid });
        centroid
    }
}

fn build_base_cells(base: &SolidBase) -> Vec<ConvexCell> {
    match base {
        SolidBase::Box { half, surface } => shapes::cell_box(DVec3::ZERO, *half, *surface)
            .into_iter()
            .collect(),
        SolidBase::CurvedStem { rings, sides, bark } => rings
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

fn merged_box_volume(a: &[DVec3], b: &[DVec3]) -> f64 {
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for &p in a.iter().chain(b.iter()) {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let s = (hi - lo).max(DVec3::ZERO);
    s.x * s.y * s.z
}
