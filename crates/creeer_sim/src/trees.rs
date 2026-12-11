//! Trees (G1.7, `docs/adr/0031-trees.md`): one generator turns a species' attributes
//! (`flora/*.ron`) into trees, so a new tree is a data entry, not code.
//!
//! - `species.rs`: the attributes, resolved and checked.
//! - `skeleton.rs` (+ `skeleton_crown.rs`): the one shape generator (ARCH §3): a tree's
//!   centreline, radius profile and branch skeleton, shared by mesh, aim, hull and solid.
//! - `grow.rs`: a tree from its species, its diameter and a seed: its archetype's skeleton
//!   scaled, the stem's taper integrals, the branches on their nodes, the crown's biomass.
//! - `place.rs`: where trees stand, cell by cell, as the loose things lie: from the planet's seed,
//!   the same on every machine, and nothing simulated: scenery until struck.
//! - `section.rs`, `chop.rs`: a cut into a stem, the wood each blow takes out of it, and whether
//!   what is left carries the tree.
//! - `felled.rs`: a felled tree's parts as rigid bodies, and a standing trunk's boxes.

use creeer_data::Data;
use creeer_math::glam::{DQuat, DVec2, DVec3};
use creeer_terrain::Terrain;

pub mod chop;
pub mod felled;
#[cfg(test)]
mod felled_tests;
pub mod form;
pub mod grow;
mod place;
pub mod section;
pub mod skeleton;
pub(crate) mod skeleton_crown;
pub(crate) mod skeleton_grow;
pub mod species;
pub mod spine;
pub(crate) mod stem_profile;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cut;
#[cfg(test)]
mod tests_hinge;
#[cfg(test)]
mod tests_skeleton;

pub use chop::Cut;
pub use felled::Part;
pub use grow::Tree;
pub use place::TREE_ID;
pub use species::Species;

/// Where the species are kept in the packs (their lists merged by name).
pub const TREES: &str = "flora/*.ron";
/// A cell of the forest's grid (m): the loose things'.
pub const TREE_CELL: f64 = 8.0;
/// Standard gravity (m/s²) for a tree's own weight.
const G: f64 = 9.806_65;
/// A crown's drag coefficient, on its outline's area: Sitka spruce's, streamlined (Mayhead;
/// in-situ Norway spruce 0.59 at 30 m/s, broadleaves 0.15–0.22 at 20 m/s, Vollsinger et al.
/// 2005).
const CROWN_DRAG: f64 = 0.35;
/// Air's density (kg/m³) for the wind on a crown.
const AIR: f64 = 1.2;
/// Heights a stem is checked at under its own weight (m apart).
const CHECKED_EVERY: f64 = 0.5;

/// The species of the packs on a planet's grid of cells.
#[derive(Clone, Debug)]
pub struct Forest {
    cells: crate::scatter::Cells,
    pub species: Vec<Species>,
    /// A clearing no tree stands in: its centre and radius (m).
    clearing: Option<(DVec3, f64)>,
    /// Grown-tree cache keyed by (species, seed, dbh bits): growing an archetype
    /// skeleton costs ~0.25 ms, and trunk collision/clearance ask for the same trees
    /// every few ticks — cached clones (cleared wholesale past the cap) keep the
    /// per-tick cost at a map lookup. Pure memoisation: values are deterministic.
    grown: GrownCache,
}

/// Memoised grown trees keyed by (species, seed, dbh bits); see `Forest::grown`.
type GrownCache =
    std::sync::Arc<std::sync::RwLock<std::collections::BTreeMap<(u16, u64, u64), Tree>>>;

/// A tree standing: its id, its base, its frame (+z up its stem), and what grows it again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    pub id: u64,
    pub base: DVec3,
    pub turn: DQuat,
    pub species: u16,
    pub seed: u64,
    pub dbh: f64,
}

impl Forest {
    /// The packs' species, for `terrain`'s planet.
    ///
    /// # Errors
    /// If a species does not load (`species.rs`).
    pub fn from_data(data: &Data, terrain: &Terrain) -> Result<Self, String> {
        Ok(Self::new(species::load(data)?, terrain))
    }

    /// The same forest with a clearing of `radius` (m) about `centre`, where no tree stands (the
    /// spawn's: a player starts in the open).
    #[must_use]
    pub fn with_clearing(mut self, centre: DVec3, radius: f64) -> Self {
        self.clearing = Some((centre, radius));
        self
    }

    /// `species` index, `seed` and `dbh` grown (cached: see the `grown` field).
    fn grow_keyed(&self, species: u16, seed: u64, dbh: f64) -> Tree {
        let key = (species, seed, dbh.to_bits());
        if let Ok(cache) = self.grown.read()
            && let Some(tree) = cache.get(&key)
        {
            return tree.clone();
        }
        let tree = Tree::grow(&self.species[usize::from(species)], seed, dbh);
        if let Ok(mut cache) = self.grown.write() {
            if cache.len() >= 512 {
                cache.clear();
            }
            cache.insert(key, tree.clone());
        }
        tree
    }

    /// `standing`, grown (cached per tree: trunk collision asks every few ticks).
    pub fn grow(&self, standing: &Standing) -> Tree {
        self.grow_keyed(standing.species, standing.seed, standing.dbh)
    }

    /// The tree a part was cut from, grown again.
    pub fn grow_part(&self, part: &Part) -> Option<Tree> {
        self.species.get(usize::from(part.species))?;
        Some(self.grow_keyed(part.species, part.seed, part.dbh))
    }
}

impl Tree {
    /// The wind's force on its crown (N, stem-local frame: `wind`'s x and y lie across the
    /// stem) in wind `wind` (m/s), and the height it acts at (m): drag on the crown's outline.
    pub fn wind_on_crown(&self, species: &Species, wind: DVec3) -> (DVec3, f64) {
        let length = self.height - self.crown_base;
        let widest = species.crown.radius.0 + species.crown.radius.1 * self.dbh;
        let outline = match species.crown.outline {
            species::Outline::Cone => 1.0,
            species::Outline::Paraboloid => 4.0 / 3.0,
            species::Outline::Ellipsoid => std::f64::consts::FRAC_PI_2,
        };
        let flat = DVec3::new(wind.x, wind.y, 0.0);
        let force = flat * (0.5 * AIR * CROWN_DRAG * outline * length * widest * flat.length());
        (force, self.crown_base + 0.5 * length)
    }

    /// Where the load on a section at height `z` bears (stem-local coordinates in its plane:
    /// the leaned stem's own frame, its centreline at the origin), and how much it presses
    /// (N): the weight above, its line of gravity meeting the section where the trunk's lean
    /// (`tilt` times the height of the centre of mass above the cut), its bow (the mass above
    /// bowed aside), the crown's asymmetry and the wind's moment together put it.
    pub fn load_at(&self, species: &Species, z: f64, wind: DVec3) -> (f64, DVec2) {
        let (mass, centre) = self.above(z);
        let weight = mass * G;
        let (force, at) = self.wind_on_crown(species, wind);
        let shift = force.truncate() * ((at - z).max(0.0) / weight.max(f64::MIN_POSITIVE));
        let lean = self.tilt * (centre.z - z) + self.bow * self.bow_factor(z);
        (weight, centre.truncate() + lean + shift)
    }

    /// The average of the centreline bow's shape over the mass above height `z`, over the
    /// mid-height bow `bow` itself: the bow of the wood a section carries. The skeleton's
    /// bow shape is `sin(π·z/H)` plus a `0.28·u²` term and the gnarl wiggle; the `sin` shape
    /// is this average's approximation (the wiggle averages near zero over the wood above).
    /// Stem slices weighted by their section, branches by their mass at their centres.
    fn bow_factor(&self, z: f64) -> f64 {
        if self.height <= 0.0 || self.bow == DVec2::ZERO {
            return 0.0;
        }
        let shape = |h: f64| creeer_math::det::sin(std::f64::consts::PI * h / self.height);
        // The stem above `z`, sliced as `stem` slices it (48 slices, section-weighted).
        #[allow(clippy::cast_precision_loss)]
        let dz = (self.height - z).max(0.0) / 48.0;
        let (mut stem_w, mut stem_s) = (0.0, 0.0);
        for k in 0..48 {
            #[allow(clippy::cast_precision_loss)]
            let h = z + (f64::from(k) + 0.5) * dz;
            let w = self.radius(h) * self.radius(h);
            stem_w += w;
            stem_s += w * shape(h);
        }
        let stem_factor = if stem_w > 0.0 { stem_s / stem_w } else { 0.0 };
        let (stem_mass, _) = self.stem_exact(z, self.height);
        let (mut mass, mut weighted) = (stem_mass, stem_mass * stem_factor);
        for node in self.nodes.iter().filter(|n| n.z > z) {
            for b in &node.branches {
                let (m, c, _) = self.branch(node, b);
                mass += m;
                weighted += m * shape(c.z);
            }
        }
        if mass > 0.0 { weighted / mass } else { 0.0 }
    }

    /// The most any part of it is used (≥ 1 breaks) standing under its own weight and `wind`
    /// (m/s, stem-local): its stem at every half metre, each branch at its base.
    pub fn self_weight(&self, species: &Species, wind: DVec3) -> f64 {
        let mut most = 0.0f64;
        let mut z = 0.0;
        while z < self.height - CHECKED_EVERY {
            let (weight, at) = self.load_at(species, z, wind);
            if let Some(s) = section::Section::cut(self.radius(z), &[]) {
                most = most.max(s.utilisation(weight, at, species.bending, species.compression));
            }
            z += CHECKED_EVERY;
        }
        for node in &self.nodes {
            for b in &node.branches {
                let out = creeer_math::det::sin(b.angle) * b.length;
                let moment = G * (b.wood * 0.25 + b.foliage * 0.5) * out;
                let modulus = std::f64::consts::FRAC_PI_4 * b.radius * b.radius * b.radius;
                most = most.max(moment / modulus / species.bending);
            }
        }
        most
    }

    /// How a cut into its stem is used (≥ 1: it goes over) under its weight and `wind`, the point
    /// (stem-local, in the cut's plane) it pivots on as it goes (its hinge's edge) and the way
    /// it goes (unit); none if nothing is left.
    pub fn at_cut(&self, species: &Species, cut: &Cut, wind: DVec3) -> Option<(f64, DVec2, DVec2)> {
        let section = section::Section::cut(self.radius(cut.z), &cut.notches(self.radius(cut.z)))?;
        let (weight, at) = self.load_at(species, cut.z, wind);
        let used = section.utilisation(weight, at, species.bending, species.compression);
        let (pivot, way) = section.hinge(at);
        Some((used, pivot, way))
    }
}
