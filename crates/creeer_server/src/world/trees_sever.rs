//! Tree upkeep split from `trees.rs` for the 400-line rule: node-bond severance by
//! load, cell making, trunk laying in tests, and entity removal.

use super::*;

/// Node bonds as a save keeps them (sorted by stem, branch): entity ids and the bond's
/// measured fields (foliage kg, anchors, break stress, base radius).
pub(super) fn bonds_to_saved(
    bonds: &[super::solids::NodeBond],
) -> Vec<(u32, u32, f64, DVec3, DVec3, f64, f64)> {
    let mut out: Vec<(u32, u32, f64, DVec3, DVec3, f64, f64)> = bonds
        .iter()
        .map(|b| {
            (
                b.stem.0,
                b.branch.0,
                b.foliage_kg,
                b.stem_local,
                b.branch_local,
                b.break_stress,
                b.base_radius,
            )
        })
        .collect();
    out.sort_by_key(|b| (b.0, b.1));
    out
}

/// Node bonds restored from a save (their sustained-overload counters start at zero).
pub(super) fn bonds_from_saved(
    bonds: Vec<(u32, u32, f64, DVec3, DVec3, f64, f64)>,
) -> Vec<super::solids::NodeBond> {
    bonds
        .into_iter()
        .map(
            |(stem, branch, foliage_kg, stem_local, branch_local, break_stress, base_radius)| {
                super::solids::NodeBond {
                    stem: EntityId(stem),
                    branch: EntityId(branch),
                    foliage_kg,
                    stem_local,
                    branch_local,
                    break_stress,
                    over_ticks: 0,
                    base_radius,
                    drag_area: 0.0,
                }
            },
        )
        .collect()
}

impl ServerWorld {
    /// Expires no-hinge severed pairs (GS-9) after 90 ticks; hinged pairs
    /// collide at hinge tear in `release_hinges`.
    pub(super) fn release_separated_pairs(&mut self) {
        let pairs: Vec<((EntityId, EntityId), u64)> = self
            .trees
            .severed_pairs
            .iter()
            .map(|(k, v)| (*k, *v))
            .collect();
        for ((stem, stump), since) in pairs {
            let (Some(bi), Some(si)) = (self.index(stem), self.index(stump)) else {
                self.trees.severed_pairs.remove(&(stem, stump));
                continue;
            };
            if self.trees.hinged.contains(&stem) {
                continue;
            }
            if self.tick.saturating_sub(since) > 90 {
                self.world.let_collide(si, bi);
                self.trees.severed_pairs.remove(&(stem, stump));
            }
        }
    }

    /// Node bonds overloaded by the load they actually carry: a bonded branch's
    /// inertia and the contacts on its own hulls, against gravity, moment
    /// about its base: junction stress `σ = |F|/A + |M|/W` sustained half a
    /// second tears fibres (a landing spike does not — ADR-0046 addendum).
    pub(super) fn sever_overloaded_bonds(&mut self) {
        // Half a second of sustained overload tears fibres; a single-tick rigid
        // landing impact resets once load settles below strength.
        let roots: Vec<EntityId> = {
            // Supported compounds are priced by the structural tick (GS-10,
            // solid_tick.rs): this pass owns only loose roots, so a bond has
            // exactly one owner per step and never commits twice.
            let mut roots: Vec<EntityId> = self
                .solids
                .bonds
                .iter()
                .map(|b| b.stem)
                .filter(|root| !self.is_rooted_root(*root))
                .collect();
            roots.dedup();
            roots
        };
        for root in roots {
            self.sever_compound_bonds(root, super::solid_tick::SEVER_OVER_TICKS);
        }
        // (roots are the bonds' stems, in sorted order)
    }

    /// Up to `n` of the cells waiting, made (the first touch of new ground generates its
    /// terrain: about 200 cells at once, when eight players' surroundings came into reach
    /// altogether, took 9 ms).
    pub(super) fn make_cells(&mut self, n: usize) {
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        for _ in 0..n {
            let Some(cell) = self.trees.pending.pop_first() else {
                return;
            };
            let trees = forest.in_cell(&self.terrain, cell);
            self.trees.cells.insert(cell, trees);
        }
    }

    /// The cells near edits made since last seen, made again at once (their trees stand on the
    /// ground, which may have moved).
    pub(super) fn remake_edited_cells(&mut self) {
        let edits = self.terrain.edits();
        if edits.len() == self.trees.edits {
            return;
        }
        let new: Vec<(DVec3, DVec3)> = (edits.log().get(self.trees.edits..).unwrap_or_default())
            .iter()
            .map(|e| e.brush().bounds())
            .collect();
        self.trees.edits = edits.len();
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        for (lo, hi) in new {
            let centre = 0.5 * (lo + hi);
            let reach = 0.5 * (hi - lo).length() + creeer_sim::trees::TREE_CELL;
            for cell in forest.cells_near(centre, reach) {
                if self.trees.cells.contains_key(&cell) {
                    let trees = forest.in_cell(&self.terrain, cell);
                    self.trees.cells.insert(cell, trees);
                }
            }
        }
    }

    /// Takes body `id` out of the world (a tree's part replaced by its pieces).
    /// When `id` is a compound root its pieces' solids, poses and foliage go
    /// with it (their bonds drop with it); a non-root piece has no body and
    /// this returns `None`.
    pub(super) fn remove_entity(&mut self, id: EntityId) -> Option<Body> {
        let i = self.index(id)?;
        let body = self.world.bodies[i].clone();
        let pieces: Vec<EntityId> = super::solids::compound_pieces(&self.solids, id)
            .iter()
            .map(|(pid, _, _)| *pid)
            .collect();
        let map = self.world.retain_bodies(|k, _| k != i);
        self.surroundings.retain(&map);
        (self.ids, self.players) = (kept(&map, &self.ids), kept(&map, &self.players));
        self.reindex();
        self.ages.by_entity.remove(&id);
        self.trees.hinged.remove(&id);
        self.trees.hinged_pivots.remove(&id);
        self.trees.hinged_strength.remove(&id);
        self.trees.rooted_anchors.remove(&id);
        self.trees.rooted.retain(|_, root| *root != id);
        let dead_cuts: Vec<u64> = self
            .trees
            .rooted_cut
            .keys()
            .filter(|tree| !self.trees.rooted.contains_key(tree))
            .copied()
            .collect();
        for tree in dead_cuts {
            self.trees.rooted_cut.remove(&tree);
        }
        let dead_pending: Vec<u64> = self
            .trees
            .rooted_pending
            .keys()
            .filter(|tree| !self.trees.rooted.contains_key(tree))
            .copied()
            .collect();
        for tree in dead_pending {
            self.trees.rooted_pending.remove(&tree);
        }
        for pid in pieces {
            self.solids.piece_pose.remove(&pid);
            self.solids.piece_hulls.remove(&pid);
            self.solids.bodies.remove(&pid);
            self.solids.stems.remove(&pid);
            self.solids.foliage.remove(&pid);
            self.solids.pending.remove(&pid);
        }
        self.solids.prev_motion.remove(&id);
        self.solids.bonds.retain(|b| b.stem != id && b.branch != id);
        self.world.wake_near(body.structure.position[0], 1.0);
        Some(body)
    }
}

#[cfg(test)]
mod pending_leak_tests {
    use super::*;
    use crate::world::tests::world;
    use creeer_sim::items::{Form, Item, Piece};

    #[test]
    fn remove_entity_prunes_staged_promotion_for_root_and_compound_pieces() {
        let mut w = world();
        let up = w.spawn().normalize();
        let piece = Piece::solid(
            "spruce_c24",
            420.0,
            Form::Block {
                size: DVec3::new(0.4, 0.2, 0.2),
            },
        );
        let root = w.add_item(Item::Piece(piece, Vec::new()), w.spawn() + up * 0.5, true);
        let (staged, align) = w.ensure_solid(root).expect("staged solid");
        assert!(w.solids.pending.contains_key(&root));

        let branch = EntityId(root.0 + 10_000);
        w.solids.piece_pose.insert(
            branch,
            (root, DVec3::X * 0.2, creeer_math::glam::DQuat::IDENTITY),
        );
        w.solids.pending.insert(branch, (staged, align));

        w.remove_entity(root).expect("removed root");
        assert!(
            !w.solids.pending.contains_key(&root),
            "root entry must be pruned from solids.pending"
        );
        assert!(
            !w.solids.pending.contains_key(&branch),
            "compound piece entry must be pruned from solids.pending"
        );
    }
}
