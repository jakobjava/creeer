//! Trees save/restore and legacy-part migration (split from `trees.rs` for
//! the 400-line rule): what was done to the trees as a save keeps it, and
//! pre-v24 down parts migrated to born compound solids at load.

use super::*;
use creeer_math::glam::DQuat;
use creeer_sim::scatter::Cell;
use creeer_sim::trees::Part;

impl ServerWorld {
    /// What was done to the trees, as a save keeps it. The legacy part/counter fields are
    /// written empty (byte-compatible; W3-8 deletes them): a down tree now saves as its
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
        let hinge_strengths: Vec<(u32, f64, f64, f64)> = t
            .hinged_strength
            .iter()
            .map(|(id, (a, w, s))| (id.0, *a, *w, *s))
            .collect();
        let stems: Vec<(u32, u64)> = self
            .solids
            .stems
            .iter()
            .map(|(id, tree)| (id.0, *tree))
            .collect();
        creeer_sim::save::SavedTrees {
            cuts: t.cuts.iter().map(|(id, c)| (*id, c.clone())).collect(),
            down: t.down.iter().map(|(id, z)| (*id, *z)).collect(),
            parts: Vec::new(),
            hinged: t.hinged.iter().map(|id| id.0).collect(),
            trunks: t.trunks as u64,
            cut_counters: Vec::new(),
            node_counters: Vec::new(),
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
            hinge_strengths,
        }
    }

    /// What a save kept of the trees. Legacy `parts` are not restored here: `persist`
    /// migrates them to born solids after the saved solids are back (one migration place).
    pub(super) fn restore_trees(&mut self, saved: creeer_sim::save::SavedTrees) {
        let t = &mut self.trees;
        t.cuts = saved.cuts.into_iter().collect();
        t.down = saved.down.into_iter().collect();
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
        self.solids.piece_pose = saved
            .pieces
            .iter()
            .map(|(pid, root, pos, turn)| (EntityId(*pid), (EntityId(*root), *pos, *turn)))
            .collect();
        t.hinged_pivots = saved
            .hinge_pivots
            .iter()
            .map(|(id, pivot, across)| (EntityId(*id), (*pivot, *across)))
            .collect();
        t.hinged_strength = saved
            .hinge_strengths
            .iter()
            .map(|(id, a, w, s)| (EntityId(*id), (*a, *w, *s)))
            .collect();
        self.solids.stems = saved
            .stems
            .iter()
            .map(|(id, tree)| (EntityId(*id), *tree))
            .collect();
        t.log = t.cuts.keys().chain(t.down.keys()).copied().collect();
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

    /// Migrates pre-v24 down parts to born compound solids at their saved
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
            let down = self.trees.down.iter().find(|(tid, z)| {
                (*z - part.from).abs() < 1e-9 && !self.solids.stems.values().any(|v| v == *tid)
            });
            if let Some((tree_id, _)) = down.map(|(tid, z)| (*tid, *z)) {
                self.solids.stems.insert(stem_id, tree_id);
            }
            // The one migration-only use of a saved part's off-counts (GS-8): its
            // still-kept branches, so branches already off in that save's day are
            // not resurrected. Runtime births enumerate their span instead.
            let kept = grown.kept(&part);
            self.attach_branches(
                &grown,
                part.species,
                stem_id,
                at,
                turn,
                (origin, turn, part.seed),
                &kept,
            );
            let Some((body, _)) = super::solids::body_for_compound(
                &mut self.solids,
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
                if let Some(solid) = self.solids.bodies.get(&stem_id).cloned()
                    && let Some(strength) =
                        self.hinge_strength(&solid, pivot_tree - shift, DVec3::Y)
                {
                    self.trees.hinged_strength.insert(stem_id, strength);
                }
            }
        }
        self.lay_trunks();
    }
}
