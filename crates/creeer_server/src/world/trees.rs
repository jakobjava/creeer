//! Trees (G1.7, ADR-0031): standing trees are scenery until struck; cuts, felled stumps, and
//! felled parts live on the server, with nearby trunks laid as fixed physics shapes.

use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::TreeCut;
use creeer_physics::world::shape::StaticShape;
use creeer_sim::scatter::Cell;
use creeer_sim::trees::{Cut, Forest, Part, Standing, Tree, chop};
use std::collections::{BTreeMap, BTreeSet};

/// The clearing about the spawn, where no tree stands (m): a player starts in the open, and the
/// play scenes (within 11 m of it) keep their ground.
pub const SPAWN_CLEARING: f64 = 30.0;
/// Ticks between two layings of the trunks about what moves.
const TRUNKS_EVERY: u64 = 10;
/// Cells made a tick, at most (about 20 µs each on ground already generated).
const CELLS_PER_TICK: usize = 4;
/// How far about a player the trunks are laid (m), and about any other body awake, beyond its
/// own reach: farther than either goes in `TRUNKS_EVERY` ticks.
pub const TRUNKS_NEAR_PLAYER: f64 = 12.0;
const TRUNKS_NEAR_BODY: f64 = 4.0;

/// What the world keeps of its trees.
#[derive(Debug, Default)]
pub(crate) struct Trees {
    pub(super) forest: Option<Arc<Forest>>,
    /// Standing trees cut into, by id.
    pub(super) cuts: BTreeMap<u64, Cut>,
    /// Felled trees: the height they were cut at (their stumps stand to it).
    pub(super) felled: BTreeMap<u64, f64>,
    /// The trees that changed, in order: clients are told from it.
    pub(super) log: Vec<u64>,
    /// Stems still on their hinge (a hinge joint to the world where the cut went over),
    /// by body id; the pivot and its across axis in the stem solid's local frame ride in
    /// `hinged_pivots` so a commit that recentres or parts the stem re-makes the hinge
    /// on the right fragment.
    pub(super) hinged: BTreeSet<EntityId>,
    pub(super) hinged_pivots: BTreeMap<EntityId, (DVec3, DVec3)>,
    /// How many of the world's fixed shapes (at their end) are trunks.
    pub(super) trunks: usize,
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

    /// Tree `id`, if it stands (not felled), and grown.
    pub(super) fn standing(&self, id: u64) -> Option<(Standing, Tree)> {
        if self.trees.felled.contains_key(&id) {
            return None;
        }
        let forest = self.trees.forest.as_ref()?;
        let standing = forest.find(&self.terrain, id)?;
        Some((standing, forest.grow(&standing)))
    }

    /// After a step: hinges let go where the notch closed, cells near new edits made again, a
    /// few waiting cells made, and the trunks laid anew every few ticks.
    pub(super) fn trees_after_step(&mut self) {
        self.sever_overloaded_bonds();
        self.release_hinges();
        self.remake_edited_cells();
        self.make_cells(CELLS_PER_TICK);
        if self.tick.is_multiple_of(TRUNKS_EVERY) {
            self.lay_trunks();
        }
    }

    /// The trunks about the players and every body awake, as boxes in the fixed geometry (the
    /// felled ones' stumps), in place of the last: of the cells made; those not yet are waiting.
    pub(super) fn lay_trunks(&mut self) {
        let kept = self.world.statics.len() - self.trees.trunks;
        self.world.statics.truncate(kept);
        let Some(forest) = self.trees.forest.clone() else {
            self.trees.trunks = 0;
            return;
        };
        let mut used = BTreeSet::new();
        let mut near: BTreeMap<u64, Standing> = BTreeMap::new();
        for (i, body) in self.world.bodies.iter().enumerate() {
            let p = body.structure.position[0];
            // About a player every cell; about any other body awake, its cells lightly sampled.
            let (reach, cells) = if self.players[i].is_some() {
                (TRUNKS_NEAR_PLAYER, forest.cells_near(p, TRUNKS_NEAR_PLAYER))
            } else if !body.sleep.asleep {
                let r = body.shapes.iter().map(|(_, s)| s.bounding_radius());
                let reach = r.fold(0.0, f64::max) + TRUNKS_NEAR_BODY;
                (reach, forest.cells_about(p, reach))
            } else {
                continue;
            };
            for cell in cells {
                used.insert(cell);
                let Some(trees) = self.trees.cells.get(&cell) else {
                    self.trees.pending.insert(cell);
                    continue;
                };
                for t in trees {
                    if (t.base - p).length() <= reach + 1.0 {
                        near.insert(t.id, *t);
                    }
                }
            }
        }
        self.trees.cells.retain(|c, _| used.contains(c));
        self.trees.pending.retain(|c| used.contains(c));
        let shapes = trunk_shapes(&forest, near.values(), &self.trees.felled);
        self.trees.trunks = shapes.len();
        self.world.statics.extend(shapes);
    }

    /// Parts on their hinge that have leant past the notch's opening: the notch closed on
    /// them, and the hinge tore (ADR-0031 decision 6).
    fn release_hinges(&mut self) {
        let hinged: Vec<EntityId> = self.trees.hinged.iter().copied().collect();
        for id in hinged {
            let Some(i) = self.index(id) else {
                self.trees.hinged.remove(&id);
                continue;
            };
            let s = &self.world.bodies[i].structure;
            let along = s.orientation[0] * DVec3::Z;
            let up = character::plumb(&self.world, s.position[0]);
            if along.dot(up) > creeer_math::det::cos(chop::OPENING) {
                continue;
            }
            let joint = (self.world.joints().iter()).position(|j| j.a.0 == i && j.b.is_none());
            if let Some(k) = joint {
                self.world.remove_joint(k);
            }
            self.trees.hinged.remove(&id);
        }
    }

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

    /// Tree `id`'s cut as clients are told it.
    fn tree_cut(&self, id: u64) -> Option<TreeCut> {
        if let Some(&z) = self.trees.felled.get(&id) {
            // The stump is the severed standing solid, notch and all: told with its
            // bytes so the client draws the very faces the blows made.
            let solid = self
                .solids
                .standing
                .get(&id)
                .map(super::solids::encode_solid)
                .unwrap_or_default();
            return Some(TreeCut {
                id,
                z,
                notches: Vec::new(),
                felled: true,
                solid,
            });
        }
        let cut = self.trees.cuts.get(&id)?;
        let (_, tree) = self.standing(id)?;
        let notches = cut.notches(tree.radius(cut.z));
        let solid = self
            .solids
            .standing
            .get(&id)
            .map(super::solids::encode_solid)
            .unwrap_or_default();
        Some(TreeCut {
            id,
            z: cut.z,
            notches: notches.iter().map(|n| (n.azimuth, n.depth)).collect(),
            felled: false,
            solid,
        })
    }
}

/// The trunks of `trees` as round segments on their skeleton centrelines — the trunk the
/// render draws, within the tolerance stated at `Tree::trunk_collision`: whole where they
/// stand, to their cut where `felled`.
pub fn trunk_shapes<'a>(
    forest: &Forest,
    trees: impl Iterator<Item = &'a Standing>,
    felled: &BTreeMap<u64, f64>,
) -> Vec<StaticShape> {
    let mut out = Vec::new();
    for t in trees {
        // The grown tree: its round segments stand on the skeleton centreline the player
        // sees (bow and flare included), not on a straight reference stem (LAWS law 4).
        let stem = forest.grow(t);
        let up_to = felled.get(&t.id).copied().unwrap_or(stem.height);
        out.extend(stem.trunk_collision(t.base, t.turn, up_to));
    }
    out
}

impl ServerWorld {
    /// What was done to the trees, as a save keeps it. The legacy part/counter fields are
    /// written empty (byte-compatible; W3-8 deletes them): a felled tree now saves as its
    /// born solids (`SOLI`), its node bonds (below), and its stump solid.
    pub(super) fn saved_trees(&self) -> creeer_sim::save::SavedTrees {
        let t = &self.trees;
        let bonds = super::trees_sever::bonds_to_saved(&self.solids.bonds);
        let pieces: Vec<(u32, u32, DVec3, DQuat)> = self
            .solids
            .piece_pose
            .iter()
            .map(|(pid, (root, pos, turn))| (pid.0, root.0, *pos, *turn))
            .collect();
        let hinge_pivots: Vec<(u32, DVec3, DVec3)> = t
            .hinged_pivots
            .iter()
            .map(|(id, (pivot, across))| (id.0, *pivot, *across))
            .collect();
        let stems: Vec<(u32, u64)> = self
            .solids
            .stems
            .iter()
            .map(|(id, tree)| (id.0, *tree))
            .collect();
        creeer_sim::save::SavedTrees {
            cuts: t.cuts.iter().map(|(id, c)| (*id, c.clone())).collect(),
            felled: t.felled.iter().map(|(id, z)| (*id, *z)).collect(),
            parts: Vec::new(),
            hinged: t.hinged.iter().map(|id| id.0).collect(),
            trunks: t.trunks as u64,
            bucks: Vec::new(),
            limbing: Vec::new(),
            cells: t.cells.keys().map(|c| c.key()).collect(),
            pending: t.pending.iter().map(|c| c.key()).collect(),
            edits: t.edits as u64,
            bonds,
            foliage: self
                .solids
                .foliage
                .iter()
                .map(|(id, seed)| (id.0, *seed))
                .collect(),
            pieces,
            hinge_pivots,
            stems,
        }
    }

    /// What a save kept of the trees. Legacy `parts` are not restored here: `persist`
    /// migrates them to born solids after the saved solids are back (one migration place).
    pub(super) fn restore_trees(&mut self, saved: creeer_sim::save::SavedTrees) {
        let t = &mut self.trees;
        t.cuts = saved.cuts.into_iter().collect();
        t.felled = saved.felled.into_iter().collect();
        t.hinged = saved.hinged.into_iter().map(EntityId).collect();
        #[allow(clippy::cast_possible_truncation)] // as many as were laid
        let trunks = saved.trunks as usize;
        t.trunks = trunks.min(self.world.statics.len());
        self.solids.bonds = super::trees_sever::bonds_from_saved(saved.bonds);
        self.solids.foliage = saved
            .foliage
            .iter()
            .map(|(id, seed)| (EntityId(*id), *seed))
            .collect();
        self.solids.piece_pose = saved.pieces.iter().map(|(pid, root, pos, turn)| {
            (EntityId(*pid), (EntityId(*root), *pos, *turn))
        }).collect();
        t.hinged_pivots = saved
            .hinge_pivots
            .iter()
            .map(|(id, pivot, across)| (EntityId(*id), (*pivot, *across)))
            .collect();
        self.solids.stems = saved
            .stems
            .iter()
            .map(|(id, tree)| (EntityId(*id), *tree))
            .collect();
        t.log = t.cuts.keys().chain(t.felled.keys()).copied().collect();
        t.pending = saved.pending.into_iter().map(Cell::from_key).collect();
        // (Legacy parts migrate in `migrate_saved_parts`, called by `persist`.)
        #[allow(clippy::cast_possible_truncation)] // as many as there were
        let edits = saved.edits as usize;
        t.edits = edits;
        // The cells made again: the same trees, from the same seed and ground.
        if let Some(forest) = t.forest.clone() {
            for key in saved.cells {
                let cell = Cell::from_key(key);
                let trees = forest.in_cell(&self.terrain, cell);
                self.trees.cells.insert(cell, trees);
            }
        }
    }

    /// Migrates pre-v24 felled parts to born compound solids at their saved
    /// poses (the one migration place): stem span + the part's still-kept
    /// branches (its span and cut list honoured: branches already off in its
    /// day stay off) as one compound body; a hinged part gets its hinge at
    /// the span's centreline point (documented approximation).
    pub(super) fn migrate_saved_parts(&mut self, parts: Vec<(u32, Part)>, hinged: Vec<u32>) {
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        for (id_u32, part) in parts {
            let id = EntityId(id_u32);
            let (Some(idx), Some(grown)) = (self.index(id), forest.grow_part(&part)) else {
                continue;
            };
            let species = &forest.species[usize::from(part.species)];
            let (pos, turn) = {
                let s = &self.world.bodies[idx].structure;
                (s.position[0], s.orientation[0])
            };
            let (_, centre, _) = grown.part_mass(&part);
            let origin = pos - turn * centre;
            if self.remove_entity(id).is_none() {
                continue;
            }
            let mut stem = grown.stem_solid(part.from, part.to.min(grown.height), &species.wood);
            let shift = stem.recenter();
            let at = origin + turn * shift;
            let stem_id = self.alloc_id();
            self.solids.bodies.insert(stem_id, stem);
            let down = self.trees.felled.iter().find(|(tid, z)| {
                (*z - part.from).abs() < 1e-9 && !self.solids.stems.values().any(|v| v == *tid)
            });
            if let Some((tree_id, _)) = down.map(|(tid, z)| (*tid, *z)) {
                self.solids.stems.insert(stem_id, tree_id);
            }
            self.attach_branches(
                &grown,
                part.species,
                stem_id,
                at,
                turn,
                (origin, turn, part.seed),
                &part,
            );
            let Some((body, _)) = super::solids::body_for_compound(
                &self.solids,
                stem_id,
                at,
                turn,
                self.items.densities.as_ref(),
            ) else {
                self.lay_compound_residue(stem_id, at);
                continue;
            };
            self.add_unlifted_with_id(body, stem_id);
            if hinged.contains(&id_u32) {
                let pivot_tree = grown.centreline_at(part.from);
                let at = origin + turn * pivot_tree;
                let joint = creeer_physics::world::joint::Joint::new(
                    &self.world,
                    ((self.index(stem_id).expect("just added"), 0), None),
                    (at, turn * DVec3::Y, turn * DVec3::Z),
                    creeer_physics::world::joint::Kind::Hinge { range: None },
                );
                self.world.join(joint);
                self.trees.hinged.insert(stem_id);
                self.trees
                    .hinged_pivots
                    .insert(stem_id, (pivot_tree - shift, DVec3::Y));
            }
        }
        self.lay_trunks();
    }
}

impl ServerWorld {
    /// Whether a thing reaching `radius` (m) across from `at` would be put down in a trunk
    /// (a stump's, to its cut): refused, as a player cannot put a crate into a tree.
    pub(super) fn clear_of_trunks(&self, at: DVec3, radius: f64) -> Result<(), String> {
        let Some(forest) = self.trees.forest.as_ref() else {
            return Ok(());
        };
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
                // Distance to the curved trunk itself: the point in the tree's frame,
                // measured from its centreline at that height (bow included).
                let stem = forest.grow(t);
                let local = t.turn.conjugate() * (at - t.base);
                let top = self.trees.felled.get(&t.id).copied().unwrap_or(stem.height);
                let across = (local - stem.centreline_at(local.z)).length();
                let r = stem.surface_radius(local.z.clamp(0.0, top));
                if local.z > -radius && local.z < top + radius && across < r + radius {
                    return Err("a tree stands there".into());
                }
            }
        }
        Ok(())
    }
}
