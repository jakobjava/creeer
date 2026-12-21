//! Trees (G1.7, ADR-0031; rooted compounds GS-9, ADR-0071 D4): a standing tree a player
//! approaches materialises as a real rooted compound solid (stem piece + branch pieces +
//! bonds, clamped at its foot); collision, aim and striking all read that one solid.
//! Untouched compounds dematerialise back to their tree record.

use super::*;
use creeer_net::message::TreeCut;
use creeer_sim::scatter::Cell;
use creeer_sim::trees::{Cut, Forest, Standing, Tree};
use std::collections::{BTreeMap, BTreeSet};

/// The clearing about the spawn, where no tree stands (m): a player starts in the open, and the
/// play scenes (within 11 m of it) keep their ground.
pub const SPAWN_CLEARING: f64 = 30.0;
/// Ticks between two materialisation scans about what moves.
const MATERIALISE_EVERY: u64 = 10;
/// Cells made a tick, at most (about 20 µs each on ground already generated).
const CELLS_PER_TICK: usize = 4;
/// How far about a player trees materialise (m), and about any other body awake, beyond its
/// own reach: farther than either goes in `MATERIALISE_EVERY` ticks.
pub const MATERIALISE_NEAR_PLAYER: f64 = 12.0;
pub(super) const MATERIALISE_NEAR_BODY: f64 = 4.0;

/// What the world keeps of its trees.
#[derive(Debug, Default)]
pub(crate) struct Trees {
    pub(super) forest: Option<Arc<Forest>>,
    /// Standing trees cut into, by id.
    pub(super) cuts: BTreeMap<u64, Cut>,
    /// Felled trees: the height they were cut at (their stumps stand to it).
    pub(super) down: BTreeMap<u64, f64>,
    /// The trees that changed, in order: clients are told from it.
    pub(super) log: Vec<u64>,
    /// Stems still on their hinge (a hinge joint to the world where the cut went over),
    /// by body id; the pivot and its across axis in the stem solid's local frame ride in
    /// `hinged_pivots` so a commit that recentres or parts the stem re-makes the hinge
    /// on the right fragment.
    pub(super) hinged: BTreeSet<EntityId>,
    pub(super) hinged_pivots: BTreeMap<EntityId, (DVec3, DVec3)>,
    /// Hinge wood strength per hinged stem: (remaining section area (m²),
    /// section modulus about the hinge axis (m³), break stress (Pa) from the
    /// material law), measured from the played solid's section at the sever
    /// (`hinge_strength`). The hinge tears by load when the fibre stress
    /// `|M|/W + |F|/A` passes it (see `release_hinges`).
    pub(super) hinged_strength: BTreeMap<EntityId, (f64, f64, f64)>,
    /// Materialised standing trees (GS-9): tree id → rooted compound root entity
    /// (its stem piece). A down tree's stump keeps the same root (the severed
    /// lower fragment, branches below the cut still bonded).
    pub(super) rooted: BTreeMap<u64, EntityId>,
    /// Each rooted compound's anchor point in its root piece frame (m): the
    /// clamped foot the Fixed joint to the world holds (the root bonds of
    /// ADR-0071 D1, enforced as the clamp). Follows recentring commits like
    /// a hinge pivot.
    pub(super) rooted_anchors: BTreeMap<EntityId, DVec3>,
    /// The height (m up the stem) of the last blow landed on each rooted tree:
    /// what `TreeCut.z` tells clients for a notched standing tree until GS-10's
    /// wire draws the stem itself. Runtime only until saved in `TREE` roots.
    pub(super) rooted_cut: BTreeMap<u64, f64>,
    /// Severed stump/butt pairs let pass at the fall (GS-9), keyed
    /// (falling stem, stump root) → tick let pass. Non-hinged pairs expire
    /// back to colliding after 90 ticks in `release_separated_pairs`;
    /// hinged pairs collide at hinge tear (`release_hinges`).
    pub(super) severed_pairs: BTreeMap<(EntityId, EntityId), u64>,
    /// Tick since each rooted tree was first seen far by the scan: untouched
    /// compounds dematerialise only after 600 ticks far (hysteresis — a tree
    /// at a sleeping stack's edge would otherwise churn materialise/demat
    /// every sleep cycle, waking the stack via `wake_around` each time).
    pub(super) rooted_far: BTreeMap<u64, u64>,
    /// Branch pieces a paced materialisation has yet to attach, per tree:
    /// (kept (node, branch) pairs still to come, next index). The stem body
    /// stands from the first scan; branches bond in paced batches after it
    /// (the tick budget — a whole crown's hulls in one tick measured ~25 ms).
    pub(super) rooted_pending: BTreeMap<u64, (Vec<(usize, usize)>, usize)>,
    /// The trees of the cells about what moves, as made; the cells waiting to be (a few a tick);
    /// and how many of the terrain's edits they have seen.
    pub(super) cells: BTreeMap<Cell, Vec<Standing>>,
    pub(super) pending: BTreeSet<Cell>,
    pub(super) edits: usize,
}

impl Trees {
    /// The packs' forest for `terrain`.
    pub(super) fn from_data(data: &Data, terrain: &Terrain, spawn: DVec3) -> Self {
        let forest = Forest::from_data(data, terrain).expect("the packs' trees load");
        Self {
            forest: Some(Arc::new(forest.with_clearing(spawn, SPAWN_CLEARING))),
            ..Self::default()
        }
    }
}

impl ServerWorld {
    /// The forest's species and placement, if the packs have trees.
    pub fn forest(&self) -> Option<&Arc<Forest>> {
        self.trees.forest.as_ref()
    }

    /// Tree `id`, if it stands (not down), and grown.
    pub(super) fn standing(&self, id: u64) -> Option<(Standing, Tree)> {
        if self.trees.down.contains_key(&id) {
            return None;
        }
        let forest = self.trees.forest.as_ref()?;
        let standing = forest.find(&self.terrain, id)?;
        Some((standing, forest.grow(&standing)))
    }

    /// After a step: hinges let go where the notch closed, cells near new edits made again, a
    /// few waiting cells made, and rooted trees materialised about what moves every few ticks.
    pub(super) fn trees_after_step(&mut self) {
        self.sever_overloaded_bonds();
        self.release_hinges();
        self.release_separated_pairs();
        self.remake_edited_cells();
        self.make_cells(CELLS_PER_TICK);
        if self.tick.is_multiple_of(MATERIALISE_EVERY) {
            self.update_rooted_trees(super::trees_rooted::MATERIALISE_PER_SCAN);
        }
    }

    /// Tree `id`'s cut as clients are told it. A down stump's severed solid rides
    /// its bytes (the client draws those faces); a standing rooted stem is
    /// collision/aim-only until GS-10's wire (no solid mesh is emitted for it:
    /// the procedural tree stays the one drawn trunk, so nothing double-draws),
    /// told only with the height of its last blow.
    fn tree_cut(&self, id: u64) -> Option<TreeCut> {
        if let Some(&z) = self.trees.down.get(&id) {
            let solid = self
                .trees
                .rooted
                .get(&id)
                .and_then(|root| self.solids.bodies.get(root))
                .map(super::solids::encode_solid)
                .unwrap_or_default();
            return Some(TreeCut {
                id,
                z,
                notches: Vec::new(),
                down: true,
                solid,
            });
        }
        let root = self.trees.rooted.get(&id)?;
        if self.solids.bodies.get(root).is_none_or(|s| s.revision <= 1) {
            return None;
        }
        Some(TreeCut {
            id,
            z: self.trees.rooted_cut.get(&id).copied().unwrap_or(0.8),
            notches: Vec::new(),
            down: false,
            solid: Vec::new(),
        })
    }
}

impl ServerWorld {
    /// Standing trees about `at` within `radius` materialised as their rooted compounds
    /// (GS-12): placement's overlap check reads a trunk through the world's contacts, the same
    /// generic body/contact check as every other solid body, so the stem's shapes must stand
    /// before the thing is put down (law 4: what is collided with is what is).
    pub(super) fn materialise_trees_about(&mut self, at: DVec3, radius: f64) {
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        let mut ids: Vec<u64> = Vec::new();
        for cell in forest.cells_near(at, radius + 1.0) {
            let made;
            let trees = match self.trees.cells.get(&cell) {
                Some(t) => t,
                None => {
                    made = forest.in_cell(&self.terrain, cell);
                    &made
                }
            };
            for t in trees {
                if self.trees.down.contains_key(&t.id) {
                    continue;
                }
                // Its trunk itself reaches the placement (a leaning or bowed trunk can from
                // farther than its base): the grown stem's surface at the point's height.
                let stem = forest.grow(t);
                let leaned = super::tree_joints::leaned_of(&forest, t);
                let local = leaned.conjugate() * (at - t.base);
                let top = stem.height;
                let across = (local - stem.centreline_at(local.z.clamp(0.0, top))).length();
                let r = stem.surface_radius(local.z.clamp(0.0, top));
                if local.z > -radius && local.z < top + radius && across < r + radius {
                    ids.push(t.id);
                }
            }
        }
        for id in ids {
            self.ensure_rooted(id);
        }
    }
}

impl ServerWorld {
    /// The trees changed since the first `told` of the log, as clients are told them (each
    /// once, as it is now), and how long the log is now.
    pub fn trees_since(&self, told: usize) -> (Vec<TreeCut>, usize) {
        let mut seen = BTreeSet::new();
        let new = (self.trees.log.get(told..).unwrap_or_default().iter())
            .filter(|id| seen.insert(**id))
            .filter_map(|&id| self.tree_cut(id))
            .collect();
        (new, self.trees.log.len())
    }
}
