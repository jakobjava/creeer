//! Standing trees materialise as rooted compounds (GS-9, ADR-0071 D4): on the
//! neighbourhood scan that used to lay static trunk boxes (12 m about a player,
//! 4 m about any body awake, paced a few cells a tick), a standing tree becomes
//! one GS-6 compound — its full-height stem piece (GS-1 `stem_solid(0, H)`) at
//! the `leaned_stem_turn` root pose (the one transform render, aim, collision
//! and strike all share, so audit row 13's lean mismatch dies by construction),
//! one branch piece per primary branch with its node bond (`attach_branches`,
//! GS-8: `carried_kg` = the branch's foliage, base radius from its solved
//! solid), clamped to the world at its foot by a Fixed joint (the root bonds
//! of ADR-0071 D1). Collision is the compound body's hulls; no statics tail.
//! An untouched compound (every piece revision 0, every bond intact, nothing
//! fastened to the tree) dematerialises back to its tree record when the scan
//! leaves it behind, and at save time (see `persist`).

use super::trees::{MATERIALISE_NEAR_BODY, MATERIALISE_NEAR_PLAYER};
use super::*;
use creeer_sim::solid::SolidBody;
use creeer_sim::trees::{Standing, Tree, spine};
use std::collections::{BTreeMap, BTreeSet};

/// Compounds materialised per scan (one per `MATERIALISE_EVERY` ticks): the
/// pacing that bounds a materialisation tick (measured in
/// `trees_rooted_tests::materialisation_tick_budget_200_tree_stand`).
pub(super) const MATERIALISE_PER_SCAN: usize = 1;
/// Branch pieces attached per scan to paced materialisations in progress
/// (their hulls and cells are built in that tick; measured ~0.1 ms a piece).
pub(super) const BRANCHES_PER_SCAN: usize = 24;

impl ServerWorld {
    /// Rooted compound root (stem piece entity) of standing tree `tree`, if it
    /// is materialised.
    pub(super) fn rooted_of(&self, tree: u64) -> Option<EntityId> {
        self.trees.rooted.get(&tree).copied()
    }

    /// Whether `id` is told and drawn with its tree, not as a body of its own: a standing
    /// stem. (A stump is a piece of wood like any other, one that is fast in the ground.)
    pub(crate) fn told_with_tree(&self, id: EntityId) -> bool {
        self.is_rooted_root(id)
            && (self.solids.stems.get(&id)).is_some_and(|tree| {
                self.trees.rooted.get(tree) == Some(&id) && !self.trees.down.contains_key(tree)
            })
    }

    /// Whether `id` is a rooted compound's root (standing stem or stump).
    pub(crate) fn is_rooted_root(&self, id: EntityId) -> bool {
        self.trees.rooted_anchors.contains_key(&id)
    }

    /// Materialises standing tree `tree` if it stands and is not yet rooted
    /// (on demand at a blow, unpaced; the scan paces the rest). A paced
    /// materialisation still in progress completes here: a blow reads the
    /// whole crown's bonds, not a partial one.
    pub(super) fn ensure_rooted(&mut self, tree: u64) -> Option<EntityId> {
        if self.rooted_of(tree).is_some() {
            if self.trees.rooted_pending.contains_key(&tree) {
                self.advance_pending(tree, usize::MAX);
            }
            return self.rooted_of(tree);
        }
        let (standing, grown) = self.standing(tree)?;
        self.materialise_with(&standing, &grown, None, None)
    }

    /// Attaches up to `budget` of tree `tree`'s pending branch pieces to its
    /// rooted compound and re-stands the body (hulls of unchanged pieces are
    /// cached, so a batch builds only its own pieces' hulls). Returns pieces
    /// attached; clears the pending record when the crown is complete (or
    /// the tree no longer stands).
    pub(super) fn advance_pending(&mut self, tree: u64, budget: usize) -> usize {
        let Some(root) = self.rooted_of(tree) else {
            self.trees.rooted_pending.remove(&tree);
            return 0;
        };
        let Some((standing, grown)) = self.standing(tree) else {
            self.trees.rooted_pending.remove(&tree);
            return 0;
        };
        let Some((kept, from)) = self.trees.rooted_pending.get(&tree).cloned() else {
            return 0;
        };
        let to = (from + budget).min(kept.len());
        if to <= from {
            self.trees.rooted_pending.remove(&tree);
            return 0;
        }
        let ((porigin, pturn), snap) =
            match (self.piece_world_pose(root), self.compound_snapshot(root)) {
                (Some(pose), Some(snap)) => (pose, snap),
                _ => {
                    self.trees.rooted_pending.remove(&tree);
                    return 0;
                }
            };
        let forest = match self.trees.forest.clone() {
            Some(f) => f,
            None => return 0,
        };
        let species = &forest.species[usize::from(standing.species)];
        let leaned =
            spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
        self.attach_branches(
            &grown,
            standing.species,
            root,
            porigin,
            pturn,
            (standing.base, leaned, standing.seed),
            &kept[from..to],
        );
        // Re-stand the body each batch (stem hulls are cached in the stem
        // solid, so a batch costs its own pieces' cells/hulls only): body
        // node and severance cache centre stay the compound's, which every
        // piece pose reads.
        self.restand_rooted_body(root, snap);
        if to >= kept.len() {
            self.trees.rooted_pending.remove(&tree);
        } else if let Some((_, ix)) = self.trees.rooted_pending.get_mut(&tree) {
            *ix = to;
        }
        to - from
    }

    /// Builds tree `standing`'s rooted compound: stem piece at the leaned root
    /// pose (a prebuilt stem only for load migration, in the same frame),
    /// every primary branch bonded, one clamped physics body. Returns the
    /// root entity. A stem too light for a body lays its pieces as residue
    /// (matter only changes form) and returns `None`.
    pub(super) fn materialise_with(
        &mut self,
        standing: &Standing,
        grown: &Tree,
        stem: Option<SolidBody>,
        branch_batch: Option<usize>,
    ) -> Option<EntityId> {
        if let Some(root) = self.rooted_of(standing.id) {
            return Some(root);
        }
        if self.trees.down.contains_key(&standing.id) {
            return None;
        }
        let forest = self.trees.forest.clone()?;
        let species = &forest.species[usize::from(standing.species)];
        let wood = species.wood.clone();
        let leaned =
            spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
        let stem = stem.unwrap_or_else(|| grown.stem_solid(0.0, grown.height, &wood));
        let root = self.alloc_id();
        self.solids.bodies.insert(root, stem);
        self.solids.stems.insert(root, standing.id);
        let kept = grown.branches_between(0.0, grown.height);
        let first_batch = branch_batch.map_or(kept.len(), |n| n.min(kept.len()));
        self.attach_branches(
            grown,
            standing.species,
            root,
            standing.base,
            leaned,
            (standing.base, leaned, standing.seed),
            &kept[..first_batch],
        );
        if first_batch < kept.len() {
            self.trees
                .rooted_pending
                .insert(standing.id, (kept, first_batch));
        }
        let Some((mut body, _, meas)) = self.rooted_body(root, standing.base, leaned) else {
            self.trees.rooted_pending.remove(&standing.id);
            self.lay_compound_residue(root, standing.base);
            return None;
        };
        // Clamped at rest by construction (the node support holds its foot);
        // born asleep (sleep_now: still count complete, so groups resting
        // on this stem can sleep too) so an untouched forest costs no steps.
        body.sleep_now();
        self.add_unlifted_with_id(body, root);
        self.refresh_compound_cache_measured(root, Some(meas));
        // The anchor: the stem foot's centreline point, in the root piece
        // frame (the stem frame until a commit recentres the piece).
        let anchor = grown.centreline_at(0.0);
        self.trees.rooted.insert(standing.id, root);
        self.trees.rooted_anchors.insert(root, anchor);
        self.clamp_rooted_body(root);
        Some(root)
    }

    /// Whether rooted compound `root` is untouched: every piece still at its
    /// birth revision (1: `SolidBody::from_base`/`from_cells` birth value,
    /// bumped by every applied cut), every bond still joining its piece, and
    /// no built node fastened to its tree's axis. Only such a compound may
    /// dematerialise (its recipe regrows it bit for bit).
    pub(super) fn rooted_untouched(&self, tree: u64, root: EntityId) -> bool {
        let pieces = super::solids::compound_pieces(&self.solids, root);
        if pieces.iter().any(|(pid, _, _)| {
            !self.solids.bodies.contains_key(pid) || self.solids.bodies[pid].revision != 1
        }) {
            return false;
        }
        let bonded = self.solids.bonds.iter().filter(|b| b.stem == root).count();
        if bonded + 1 != pieces.len() {
            return false;
        }
        // Nothing fastened to this tree's axis.
        let Some((standing, _)) = self.standing(tree) else {
            return false;
        };
        let Some(forest) = self.trees.forest.as_ref() else {
            return false;
        };
        self.building
            .built
            .keys()
            .filter_map(|&id| self.index(id))
            .all(|i| {
                let s = &self.world.bodies[i].structure;
                (0..s.node_count()).all(|n| {
                    let fastened = s.held_fast(n) || self.tied_tree(i, n).is_some();
                    !fastened
                        || super::tree_joints::on_axis(forest, &standing, s.position[n]).is_none()
                })
            })
    }

    /// Dematerialises tree `tree`'s rooted compound back to its record, if it
    /// is untouched and still standing. Its body, pieces, bonds and clamp go;
    /// the tree record (cell, seed) is the whole truth again.
    pub(super) fn dematerialise_tree(&mut self, tree: u64) -> bool {
        let Some(root) = self.rooted_of(tree) else {
            return false;
        };
        if self.trees.down.contains_key(&tree) || !self.rooted_untouched(tree, root) {
            return false;
        }
        self.remove_entity(root);
        self.trees.rooted.remove(&tree);
        self.trees.rooted_anchors.remove(&root);
        self.trees.rooted_cut.remove(&tree);
        self.trees.rooted_pending.remove(&tree);
        self.trees.rooted_far.remove(&tree);
        true
    }

    /// The neighbourhood scan (in place of laying trunks): trees about players
    /// (12 m) and awake bodies (their reach + 4 m) materialise, paced at most
    /// `limit` a scan in id order; untouched compounds left behind
    /// dematerialise. Cells not yet made wait (paced `make_cells`, as before).
    pub(super) fn update_rooted_trees(&mut self, limit: usize) {
        let Some(forest) = self.trees.forest.clone() else {
            return;
        };
        let mut used = BTreeSet::new();
        let mut near: BTreeMap<u64, Standing> = BTreeMap::new();
        for (i, body) in self.world.bodies.iter().enumerate() {
            // A rooted compound does not keep itself materialised.
            if self.trees.rooted_anchors.contains_key(&self.ids[i]) {
                continue;
            }
            let p = body.structure.position[0];
            let (reach, cells) = if self.players[i].is_some() {
                (
                    MATERIALISE_NEAR_PLAYER,
                    forest.cells_near(p, MATERIALISE_NEAR_PLAYER),
                )
            } else if !body.sleep.asleep {
                let r = body.shapes.iter().map(|(_, s)| s.bounding_radius());
                let reach = r.fold(0.0, f64::max) + MATERIALISE_NEAR_BODY;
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
        // Untouched compounds the scan has left behind go back to recipes,
        // after 600 ticks continuously far (hysteresis, see `rooted_far`).
        let rooted_ids: Vec<u64> = self.trees.rooted.keys().copied().collect();
        for id in &rooted_ids {
            if near.contains_key(id) {
                self.trees.rooted_far.remove(id);
            } else {
                let since = *self.trees.rooted_far.entry(*id).or_insert(self.tick);
                if self.tick.saturating_sub(since) > 600 {
                    self.dematerialise_tree(*id);
                }
            }
        }
        // Branch batches for materialisations in progress first (bounded
        // pieces a scan, in id order), then new stems paced.
        let mut budget = BRANCHES_PER_SCAN;
        while budget > 0 {
            let Some(&id) = self.trees.rooted_pending.keys().next() else {
                break;
            };
            let used = self.advance_pending(id, budget);
            if used == 0 {
                if self.trees.rooted_pending.contains_key(&id) {
                    break;
                }
                continue;
            }
            budget -= used;
        }
        // Materialise paced, in id order (the scan's own order, deterministic).
        // A scan that advanced a branch batch does not also start a new stem:
        // one materialisation job a scan keeps the worst tick inside budget.
        let mut made = 0usize;
        for (id, standing) in &near {
            if budget < BRANCHES_PER_SCAN {
                break;
            }
            if made >= limit {
                break;
            }
            if self.trees.rooted.contains_key(id) || self.trees.down.contains_key(id) {
                continue;
            }
            let grown = forest.grow(standing);
            // A new stem's first batch is small: its hulls are built this
            // scan, the rest of its crown rides later batch scans.
            if self
                .materialise_with(standing, &grown, None, Some(8))
                .is_some()
            {
                made += 1;
            }
        }
    }

    /// Every tree about what moves materialised now (tests and staging): all
    /// waiting cells made, then the scan unpaced.
    #[cfg(test)]
    pub(super) fn materialise_now(&mut self) {
        self.make_cells(usize::MAX);
        // Drain paced batches until a scan both creates no new stem and
        // leaves nothing pending (the first scans only populate waiting
        // cells, so pending-empty alone would break far too early).
        let mut last_rooted = usize::MAX;
        for _ in 0..4096 {
            self.update_rooted_trees(usize::MAX);
            self.make_cells(usize::MAX);
            if self.trees.rooted_pending.is_empty() && self.trees.rooted.len() == last_rooted {
                break;
            }
            last_rooted = self.trees.rooted.len();
        }
    }
}
