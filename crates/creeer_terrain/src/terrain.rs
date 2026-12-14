//! The terrain of one planet: its generator, the shared height tiles, the player's edits,
//! and queries of the density field.

use crate::chunk::{ChunkKey, ChunkSamples, Occupancy};
use crate::datum::Datum;
use crate::edits::{Edit, Edits};
use crate::geology::Geology;
use crate::levels::Levels;
use crate::occlusion;
use crate::planet::Planet;
use crate::surface_nets::{self, Site, TerrainMesh, WorldMesh};
use crate::tiles::{HeightCache, HeightSampler};
use creeer_math::glam::DVec3;
use std::cell::RefCell;
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock, RwLockReadGuard, Weak};

/// Height tiles kept in memory (about 18 KB each).
const HEIGHT_TILES: usize = 4096;

static NEXT_TERRAIN_ID: AtomicU64 = AtomicU64::new(1);

type SnapCache = Option<(u64, u64, Weak<Edits>)>;
type WinCache = Option<(u64, u64, ChunkKey, Arc<Vec<Edit>>)>;

thread_local! {
    /// Weak edits-snapshot cache (lock-free reads; weak so share-on-write rarely clones, M5a).
    static LOCAL_EDITS: RefCell<SnapCache> = const { RefCell::new(None) };
    /// Memoised raw edit window of one chunk build (M5b).
    static EDIT_WINDOW: RefCell<WinCache> = const { RefCell::new(None) };
}

/// Read guard over the shared edits snapshot, dereferencing to `Edits`.
#[derive(Debug)]
pub struct EditsGuard<'a>(RwLockReadGuard<'a, Arc<Edits>>);

impl Deref for EditsGuard<'_> {
    type Target = Edits;

    fn deref(&self) -> &Edits {
        &self.0
    }
}

/// A planet's terrain, shared by the simulation and the mesh workers.
#[derive(Debug)]
pub struct Terrain {
    id: u64,
    planet: Arc<Planet>,
    heights: HeightCache,
    edits: RwLock<Arc<Edits>>,
    edits_version: AtomicU64,
}

impl Terrain {
    /// The terrain of `planet`.
    pub fn new(planet: Planet) -> Self {
        let planet = Arc::new(planet);
        let heights = HeightCache::new(Arc::clone(&planet.elevation), HEIGHT_TILES);
        Self {
            id: NEXT_TERRAIN_ID.fetch_add(1, Ordering::Relaxed),
            planet,
            heights,
            edits: RwLock::new(Arc::new(Edits::default())),
            edits_version: AtomicU64::new(1),
        }
    }

    /// Another terrain of the same planet, with its own edits (another machine's: a game's
    /// clients each have their own).
    pub fn sibling(&self) -> Self {
        Self {
            id: NEXT_TERRAIN_ID.fetch_add(1, Ordering::Relaxed),
            planet: Arc::clone(&self.planet),
            heights: HeightCache::new(Arc::clone(&self.planet.elevation), HEIGHT_TILES),
            edits: RwLock::new(Arc::new(Edits::default())),
            edits_version: AtomicU64::new(1),
        }
    }

    /// The planet.
    pub fn planet(&self) -> &Planet {
        &self.planet
    }

    /// The height tiles.
    pub fn heights(&self) -> &HeightCache {
        &self.heights
    }

    /// The edits so far.
    pub fn edits(&self) -> EditsGuard<'_> {
        EditsGuard(
            self.edits
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// The edits version: bumped by every edit, replacement and wholesale replacement.
    /// A build stamped with an older version was built across an edit (the terrain
    /// streamer's stale check).
    pub fn edits_version(&self) -> u64 {
        self.edits_version.load(Ordering::Acquire)
    }

    /// Applies an edit, share-on-write: mutated in place unless another thread is reading
    /// the snapshot this instant, so a blow costs its index cells, never a log clone (M5a).
    pub fn edit(&self, edit: Edit) {
        let mut edits = self
            .edits
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::make_mut(&mut edits).push(edit);
        self.edits_version.fetch_add(1, Ordering::Release);
    }

    /// Replaces edit `k` in its place ([`Edits::replace`]).
    pub fn replace_edit(&self, k: usize, edit: Edit) {
        let mut edits = self
            .edits
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::make_mut(&mut edits).replace(k, edit);
        self.edits_version.fetch_add(1, Ordering::Release);
    }

    /// Replaces all edits (loading a save).
    pub fn set_edits(&self, edits: Edits) {
        let mut guard = self
            .edits
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Arc::new(edits);
        self.edits_version.fetch_add(1, Ordering::Release);
    }

    /// Runs `f` with a consistent snapshot of the current edits, lock-free on the hot path:
    /// a weak cache hit gated by version, else one read-lock and an `Arc` clone (M5a).
    fn with_edits<R>(&self, f: impl FnOnce(&Edits) -> R) -> R {
        let ver = self.edits_version.load(Ordering::Acquire);
        let hit = LOCAL_EDITS.with(|cell| {
            cell.try_borrow().ok().and_then(|slot| {
                slot.as_ref()
                    .filter(|(id, v, _)| *id == self.id && *v == ver)
                    .and_then(|(_, _, weak)| weak.upgrade())
            })
        });
        if let Some(edits) = hit {
            return f(&edits);
        }
        let arc = Arc::clone(&self.edits().0);
        let out = f(&arc);
        LOCAL_EDITS.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                *slot = Some((self.id, ver, Arc::downgrade(&arc)));
            }
        });
        out
    }

    /// The raw edit window of `key` (brush bounds overlapping the box widened by eight
    /// cells — a superset of every per-chunk ask), memoised per version on this thread:
    /// one index query per chunk build (audit M5b).
    pub(crate) fn edit_window(&self, key: ChunkKey) -> Arc<Vec<Edit>> {
        let ver = self.edits_version.load(Ordering::Acquire);
        let hit = EDIT_WINDOW.with(|cell| {
            cell.try_borrow().ok().and_then(|slot| {
                slot.as_ref()
                    .filter(|(id, v, k, _)| *id == self.id && *v == ver && *k == key)
                    .map(|(_, _, _, window)| Arc::clone(window))
            })
        });
        if let Some(window) = hit {
            return window;
        }
        let grow = DVec3::splat(8.0 * key.cell_size());
        let (lo, hi) = (
            key.origin() - grow,
            key.origin() + DVec3::splat(key.size()) + grow,
        );
        let raw: Vec<Edit> = {
            let edits = self.edits();
            edits
                .candidates(lo, hi, 0.0)
                .into_iter()
                .map(|i| edits.log()[i as usize])
                .filter(|e| {
                    let (blo, bhi) = e.brush().bounds();
                    blo.cmple(hi).all() && bhi.cmpge(lo).all()
                })
                .collect()
        };
        let window = Arc::new(raw);
        EDIT_WINDOW.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                *slot = Some((self.id, ver, key, Arc::clone(&window)));
            }
        });
        window
    }

    /// Height (m) of the generated surface above the datum under `p`, at full resolution.
    pub fn surface_height(&self, p: DVec3) -> f64 {
        self.heights.height_finest(p)
    }

    /// Density (m) at `p` at full resolution, edits included: the height above the surface
    /// (along the vertical; negative in rock).
    pub fn density(&self, p: DVec3) -> f64 {
        let generated = if p == DVec3::ZERO {
            -self.planet.datum.polar_radius
        } else {
            p.length() - self.planet.datum.radius(p) - self.heights.height_finest(p)
        };
        self.with_edits(|e| e.density(p, generated))
    }

    /// Density (m) at `p` as generated, before any edit.
    pub fn generated_density(&self, p: DVec3) -> f64 {
        if p == DVec3::ZERO {
            -self.planet.datum.polar_radius
        } else {
            p.length() - self.planet.datum.radius(p) - self.heights.height_finest(p)
        }
    }

    /// The density and its gradient at `p` (the gradient points into the air). The distance to
    /// the surface is about `density / |gradient|`. The gradient is exact: the derivative of
    /// the interpolated heights, the datum and the distance from the centre (one height
    /// lookup), carried through the rounded max or min of each edit near `p`
    /// (`edit_gradient.rs`). The value is [`Self::density`]'s, bit for bit.
    pub fn density_gradient(&self, p: DVec3) -> (f64, DVec3) {
        if p == DVec3::ZERO {
            return (self.density(p), DVec3::ZERO); // the centre: no direction, no slope
        }
        let (height, height_gradient) = self.heights.height_gradient_finest(p);
        let (radius, radius_gradient) = self.planet.datum.radius_gradient(p);
        let length = p.length();
        let generated = (
            length - radius - height,
            p / length - radius_gradient - height_gradient,
        );
        self.with_edits(|e| e.density_gradient(p, generated))
    }

    /// The rock at `p` (material id), edits included; `None` in air.
    pub fn rock_at(&self, p: DVec3) -> Option<u16> {
        self.rock_deposit(p).map(|(rock, _)| rock)
    }

    /// The rock at `p` and the deposit hit it was sampled with, edits included; `None` in
    /// air. One sample makes both: on a steep slope the soil cover scales away, exposing
    /// a shallow deposit whose grade belongs to the rock actually there — grading dug
    /// ground from a separate full-cover sample would miss the deposit entirely (still
    /// in its soil column) and pay average grade for ore (or the reverse at a rim).
    /// A fill's rock has no hit.
    pub fn rock_deposit(
        &self,
        p: DVec3,
    ) -> Option<(u16, Option<crate::geology::deposits::DepositHit>)> {
        if self.density(p) >= 0.0 {
            return None;
        }
        let near: Vec<Edit> = self.edits().near(p).copied().collect();
        // A fill naming a rock this planet does not have (a poisoned save, a hostile
        // server's mirror) reads as the generator's rock: callers index the rock table
        // with this id, and must never be handed a bogus one.
        let fill = Edits::material(&near, p, 0.0)
            .filter(|rock| usize::from(*rock) < self.planet.geology.rocks.rocks.len());
        Some(match fill {
            Some(rock) => (rock, None),
            None => {
                // The same soil rule as the meshes: none on steep natural slopes.
                let slope = natural_slope(&self.planet.datum, &mut self.heights.sampler(1.0), p);
                let cover = Geology::cover_on_slope(slope);
                let geology = &self.planet.geology;
                let deposits = geology.deposits_near(p, 0.0);
                let sample = geology.sample(p, self.surface_height(p), &deposits, cover);
                (sample.rock, sample.deposit)
            }
        })
    }

    /// The mesh of a chunk, with each vertex's rock as its material; `None` if the chunk
    /// holds no surface.
    pub fn mesh_chunk(&self, key: ChunkKey) -> Option<TerrainMesh> {
        let (samples, world) = self.mesh_world(key)?;
        let mut mesh = world.local(key.origin());
        if mesh.is_empty() {
            return None;
        }
        mesh.openness = occlusion::openness(&samples, &mesh);
        // Generated terrain is a height field: open to the sky everywhere. Only edits make
        // caves, and only fine chunks resolve them.
        if key.level <= SKY_VIEW_LEVELS && !self.chunk_edits(key).is_empty() {
            self.add_sky_view(key, &mut mesh);
        }
        Some(mesh)
    }

    /// A chunk's samples and its mesh in world coordinates, before shading.
    pub(crate) fn mesh_world(&self, key: ChunkKey) -> Option<(ChunkSamples, WorldMesh)> {
        if self.occupancy(key) != Occupancy::Mixed {
            return None;
        }
        let samples = self.sample_chunk(key);
        if !samples.has_surface() {
            return None;
        }
        let mut levels = Levels::new(self, key);
        // The rock each vertex shows: at the natural surface, or a dug wall's at its depth.
        let mut bands = self.bands(key);
        let world = surface_nets::mesh_world(&samples, &mut |point, normal, site| {
            let refined = match site {
                Site::Cell { low, edge } => levels.refine(point, normal, (low, edge)),
                Site::Cap { depth } => levels.fixed(point, normal, depth),
            };
            let rock = bands.rock(refined.anchor);
            (refined, rock)
        });
        Some((samples, world?))
    }

    /// Darkens vertices that rock hides from the sky (tunnels, overhangs): three rays
    /// around the vertical, 32 m long, through the full terrain with its edits. Openness
    /// becomes local × (0.2 + 0.8 × open rays / 3).
    ///
    /// A ray marches in steps of half the density (the height above the ground; for an edit,
    /// at most its distance to the brush), at least a quarter metre: fixed samples at 1, 2,
    /// 4, … 32 m stepped over thin roofs (found in F5).
    fn add_sky_view(&self, key: ChunkKey, mesh: &mut TerrainMesh) {
        let reach = SKY_VIEW_REACH + key.size();
        let (lo, hi) = (key.origin(), key.origin() + DVec3::splat(key.size()));
        let edits = self.edits().affecting(lo - reach, hi + reach, 0.0);
        let datum = self.planet.datum;
        let mut sampler = self.heights.sampler(1.0);
        let round = crate::edits::round(crate::edits::FINEST_CELL);
        let mut density = |q: DVec3| {
            let generated = generated(&datum, &mut sampler, q);
            edits.iter().fold(generated, |d, e| e.apply(q, d, round))
        };
        let mut blocked = |p: DVec3, ray: DVec3| {
            let mut s = SKY_VIEW_START;
            while s <= SKY_VIEW_REACH {
                let d = density(p + ray * s);
                if d < 0.0 {
                    return true;
                }
                s += (0.5 * d).max(SKY_VIEW_MIN_STEP);
            }
            false
        };
        for v in 0..mesh.positions.len() {
            let p = key.origin() + mesh.anchor(v).as_dvec3();
            let up = p.normalize();
            let (east, _) = crate::geology::deposits::tangent_frame(up);
            let rays = [
                up,
                (up + east * 0.5).normalize(),
                (up - east * 0.5).normalize(),
            ];
            let open = rays.iter().filter(|&&r| !blocked(p, r)).count();
            #[allow(clippy::cast_precision_loss)] // 0..=3
            let view = open as f32 / 3.0;
            mesh.openness[v] *= 0.2 + 0.8 * view;
        }
    }
}

/// Finest levels whose edited chunks get a sky view (cells up to 4 m).
const SKY_VIEW_LEVELS: u8 = crate::chunk::METRE_LEVEL + 2;
/// Where sky-view rays start, past the vertex's own surface (m).
const SKY_VIEW_START: f64 = 1.0;
/// Length of the sky-view rays (m).
const SKY_VIEW_REACH: f64 = 32.0;
/// Smallest step of a sky-view ray (m): rock thinner than this may be missed.
const SKY_VIEW_MIN_STEP: f64 = 0.25;

/// The slope of the ground as generated under `p` (rad from the vertical), which decides where
/// soil stays (`Geology::cover_on_slope`) whatever was dug there since: a dug wall is steep, but
/// its column's soil is not gone (judged by the wall, a hole in soil drew its walls and rims as
/// the sandstone beneath, in jagged spikes, and its walls dug as sandstone: G2.9).
pub(crate) fn natural_slope(datum: &Datum, sampler: &mut HeightSampler<'_>, p: DVec3) -> f64 {
    let (_, height) = sampler.height_gradient(p);
    let (_, radius) = datum.radius_gradient(p);
    let up = p.normalize();
    (up - radius - height).angle_between(up)
}

/// The generated density at `p` (m): its height above the surface, from `sampler`'s heights.
/// The planet's centre has no direction to look up a height in and is deep rock (it gave NaN,
/// read as air: a hidden bubble in the coarsest chunks, found in F5).
pub(crate) fn generated(datum: &Datum, sampler: &mut HeightSampler<'_>, p: DVec3) -> f64 {
    if p == DVec3::ZERO {
        return -datum.polar_radius;
    }
    p.length() - datum.radius(p) - sampler.height(p)
}
