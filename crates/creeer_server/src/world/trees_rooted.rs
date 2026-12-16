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

use super::*;
use super::trees::{MATERIALISE_NEAR_BODY, MATERIALISE_NEAR_PLAYER};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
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

    /// Whether `id` is a rooted compound's root (standing stem or stump): such
    /// roots are never replicated as solid entities (the standing trunk draws
    /// procedurally and the stump through `TreeCut` bytes until GS-10's wire;
    /// emitting a solid mesh for them would double-draw).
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
        let leaned = spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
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
            self.trees.rooted_pending.insert(standing.id, (kept, first_batch));
        }
        let Some((mut body, _)) = self.rooted_body(root, standing.base, leaned) else {
            self.trees.rooted_pending.remove(&standing.id);
            self.lay_compound_residue(root, standing.base);
            return None;
        };
        // Clamped at rest by construction (the Fixed joint below holds its
        // foot); born asleep so an untouched forest costs no solver steps.
        body.sleep.asleep = true;
        self.add_unlifted_with_id(body, root);
        self.refresh_compound_cache(root);
        // The anchor: the stem foot's centreline point, in the root piece
        // frame (the stem frame until a commit recentres the piece).
        let anchor = grown.centreline_at(0.0);
        self.trees.rooted.insert(standing.id, root);
        self.trees.rooted_anchors.insert(root, anchor);
        self.clamp_rooted_body(root);
        Some(root)
    }

    /// Clamps rooted `root`'s body node (position + orientation fixed:
    /// `Support::Clamped`, the root bonds of ADR-0071 D1 enforced as solver
    /// support masks at the node — no joint group for a walking character to
    /// drag into its solve; measured ~16 ms/tick for a 42-tree stand stepping
    /// as awake Fixed-joint groups, GS-9 probe). At rest it goes straight to
    /// sleep under its present loads.
    pub(super) fn clamp_rooted_body(&mut self, root: EntityId) {
        let Some(idx) = self.index(root) else { return };
        let body = &mut self.world.bodies[idx];
        body.structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
        body.solver.reset_history(&body.structure);
        if body.structure.velocity[0].length_squared() < 1e-12
            && body.structure.angular_velocity[0].length_squared() < 1e-12
        {
            body.sleep_now();
        } else {
            body.wake();
        }
    }

    /// Frees rooted `root`'s body node again (its clamp followed a fragment).
    pub(super) fn unclamp_rooted_body(&mut self, root: EntityId) {
        let Some(idx) = self.index(root) else { return };
        let body = &mut self.world.bodies[idx];
        body.structure
            .set_support(0, creeer_physics::structure::Support::Free);
        body.solver.reset_history(&body.structure);
        body.wake();
    }

    /// Whether rooted compound `root` is untouched: every piece still at its
    /// birth revision (1: `SolidBody::from_base`/`from_cells` birth value,
    /// bumped by every applied cut), every bond still joining its piece, and
    /// no built node fastened to its tree's axis. Only such a compound may
    /// dematerialise (its recipe regrows it bit for bit).
    pub(super) fn rooted_untouched(&self, tree: u64, root: EntityId) -> bool {
        let pieces = super::solids::compound_pieces(&self.solids, root);
        if pieces
            .iter()
            .any(|(pid, _, _)| !self.solids.bodies.contains_key(pid) || self.solids.bodies[pid].revision != 1)
        {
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
                    !s.held_fast(n)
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
        // Untouched compounds the scan has left behind go back to recipes.
        let far: Vec<u64> = self
            .trees
            .rooted
            .keys()
            .copied()
            .filter(|id| !near.contains_key(id))
            .collect();
        for id in far {
            self.dematerialise_tree(id);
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
            if self.materialise_with(standing, &grown, None, Some(8)).is_some() {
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

    /// Builds rooted `root`'s clamped body at its root pose (`origin`, `turn`
    /// place the root piece frame): exact compound mass/inertia/centre from
    /// the GS-6 registry sum, but hulls from the stem piece only. Branch
    /// pieces ride the registry (bonds, poses, severance) without hulls while
    /// rooted — 155 branch pieces × 2 hulls a tree measured ~25 ms/tick of
    /// detect against neighbours (2026-12-16 probe), for collision nobody can
    /// reach on a standing crown; the fall builds the full hull set
    /// (`body_for_compound`, GS-8) when branches can fall. Returns the body
    /// and the centre of mass in the root frame.
    pub(super) fn rooted_body(
        &mut self,
        root: EntityId,
        origin: DVec3,
        turn: creeer_math::glam::DQuat,
    ) -> Option<(super::Body, DVec3)> {
        let pieces = super::solids::compound_pieces(&self.solids, root);
        let Some((mass, centre, inertia)) = super::solids::compound_mass(&self.solids, root, &pieces) else {
            return None;
        };
        let stem = self.solids.bodies.get(&root)?.clone();
        let stem = &stem;
        // Stem hulls as contiguous spans of at most 3 ring cells (in build
        // order, root to tip): the least-bloat regrouping `physics_hulls`
        // does for a general solid measured ~17 ms fresh for one stem
        // (GS-9 probe) — a stem's neighbours are its least-bloat partners
        // anyway. Each span hulls from sampled ring points (first/middle/
        // last cell, every second vertex: a 10-gon decimation of the
        // 20-sided rings), because Quickhull over a span's full ring points
        // measured ~1.6 ms a span while sampled points cost ~0.4 ms.
        // Deviation: decimation flats at cos(π/10) ≈ 0.95 of the surface
        // radius (~5% of radius, inside the walk test's surface-radius
        // penetration bound) plus the span chord the mid ring bounds.
        // Span hulls are cached per stem revision in the piece-hulls cache
        // (cap sentinel `usize::MAX`, stored about the stem centroid): a
        // branch batch's restand then only translates cached hulls to the new
        // compound centre instead of re-running Quickhull per span.
        let (_, stem_cen, _) = stem.mass_properties();
        let cached = self
            .solids
            .piece_hulls
            .get(&root)
            .filter(|c| c.cap == usize::MAX && c.revision == stem.revision)
            .map(|c| c.hulls.clone());
        let mut hulls = match cached {
            Some(hulls) => hulls
                .into_iter()
                .map(|h| h.about(centre - stem_cen))
                .collect(),
            None => {
        let cells = stem.cells();
        // Spans of at most 3 ring cells: wider spans cone across the root
        // flare and stand centimetres proud of the drawn trunk there
        // (measured +4 cm at 1.5 m up a flared spruce, GS-9 probe), which
        // the walk-into and fasten-to checks read as the trunk's surface.
        let per = 3usize;
                let mut built = Vec::new();
                let mut about_centre = Vec::new();
                for span in cells.chunks(per) {
                    let mut chosen: Vec<&creeer_sim::solid::ConvexCell> =
                        vec![&span[0], &span[span.len() - 1]];
                    if span.len() > 2 {
                        chosen.push(&span[span.len() / 2]);
                    }
                    let pts: Vec<DVec3> = chosen
                        .iter()
                        .flat_map(|c| c.vertices.iter().step_by(2).copied())
                        .collect();
                    if let Ok((hull, cen)) = creeer_physics::world::hull::Hull::new(&pts) {
                        built.push(hull.clone().about(stem_cen - cen));
                        about_centre.push(hull.about(centre - cen));
                    }
                }
                let (smass, scen, sinertia) = stem.mass_properties();
                self.solids.piece_hulls.insert(
                    root,
                    super::solids::CachedPieceHulls {
                        revision: stem.revision,
                        pos: DVec3::ZERO,
                        turn: creeer_math::glam::DQuat::IDENTITY,
                        cap: usize::MAX,
                        mass: smass,
                        centroid: scen,
                        inertia: sinertia,
                        hulls: built,
                    },
                );
                about_centre
            }
        };
        if hulls.is_empty() {
            return None;
        }
        let mut iter = hulls.into_iter();
        let first = iter.next()?;
        let at = origin + turn * centre;
        let mut body = super::Body::rigid_with(
            creeer_physics::world::shape::Shape::Hull(std::sync::Arc::new(first)),
            mass,
            inertia,
            at,
            DT,
        );
        for hull in iter {
            body.shapes
                .push((0, creeer_physics::world::shape::Shape::Hull(std::sync::Arc::new(hull))));
        }
        body.structure.orientation[0] = turn;
        // The clamp itself (see `clamp_rooted_body`): node fixed in the solver.
        body.structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
        if let Some(d) = self.items.densities.as_ref() {
            d.tag_solid(&mut body, stem);
        }
        body.solver.reset_history(&body.structure);
        Some((body, centre))
    }

    /// Re-stands rooted `root`'s clamped body from its current pieces on the
    /// pose/motion in `snap` (the `rebuild_compound_body` contract, stem
    /// hulls only): the anchor joint follows the new centre.
    pub(super) fn restand_rooted_body(
        &mut self,
        root: EntityId,
        snap: (DVec3, creeer_math::glam::DQuat, DVec3, DVec3, DVec3),
    ) -> bool {
        let (root_origin, root_turn, old_pos, vel, spin) = snap;
        let Some(idx) = self.index(root) else {
            return false;
        };
        let asleep = self.world.bodies[idx].sleep.asleep;
        let Some((mut body, centre)) = self.rooted_body(root, root_origin, root_turn) else {
            self.solids.compound_cache.remove(&root);
            return false;
        };
        body.structure.velocity[0] = vel + spin.cross(body.structure.position[0] - old_pos);
        body.structure.angular_velocity[0] = spin;
        body.sleep.asleep = asleep;
        self.world.replace(idx, body);
        // A replaced body loses its sleep-load record with its solver
        // history: re-sleep properly under present loads (or wake cleanly).
        if asleep {
            let b = &mut self.world.bodies[idx];
            if b.structure.velocity[0].length_squared() < 1e-12
                && b.structure.angular_velocity[0].length_squared() < 1e-12
            {
                b.sleep_now();
            } else {
                b.wake();
            }
        }
        self.solids
            .prev_motion
            .insert(root, (self.world.bodies[idx].structure.velocity[0], spin));
        self.changed.push(root);
        self.refresh_compound_cache(root);
        true
    }

    /// Replaces rooted `root`'s stem piece with `solid` (same frame: the
    /// strike path's in-place commit) and re-stands its clamped body on the
    /// pose it had, so the stem frame — centreline coordinates — never shifts
    /// under blows landed on it.
    pub(super) fn replace_stem_piece(&mut self, root: EntityId, solid: SolidBody) -> bool {
        let Some(snap) = self.compound_snapshot(root) else {
            return false;
        };
        self.solids.bodies.insert(root, solid);
        self.restand_rooted_body(root, snap)
    }

    /// Encoded spec bytes of rooted compound `root` (stem + branch pieces):
    /// the materialisation payload one tree costs (bounded in tests).
    #[cfg(test)]
    pub(super) fn rooted_spec_bytes(&self, root: EntityId) -> usize {
        super::solids::compound_pieces(&self.solids, root)
            .iter()
            .filter_map(|(pid, _, _)| self.solids.bodies.get(pid))
            .map(super::solids::encode_solid)
            .map(|b| b.len())
            .sum()
    }

    /// A hash of rooted compound `root`'s specs and piece poses: an untouched
    /// tree dematerialised and re-materialised hashes equal (its recipe
    /// regrows the same matter).
    #[cfg(test)]
    pub(super) fn rooted_spec_hash(&self, root: EntityId) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x0100_0193);
        };
        // Entity ids are deliberately not hashed: a re-materialisation hands
        // out fresh ones for the same matter.
        for (k, (pid, pos, turn)) in super::solids::compound_pieces(&self.solids, root)
            .iter()
            .enumerate()
        {
            mix(k as u64);
            if let Some(solid) = self.solids.bodies.get(pid) {
                for b in super::solids::encode_solid(solid) {
                    mix(u64::from(b));
                }
            }
            for v in [pos.x, pos.y, pos.z, turn.x, turn.y, turn.z, turn.w] {
                mix(v.to_bits());
            }
        }
        for b in self.solids.bonds.iter().filter(|b| b.stem == root) {
            mix(b.break_stress.to_bits());
            for v in [
                b.foliage_kg,
                b.stem_local.x,
                b.stem_local.y,
                b.stem_local.z,
                b.branch_local.x,
                b.branch_local.y,
                b.branch_local.z,
                b.base_radius,
            ] {
                mix(v.to_bits());
            }
        }
        h
    }
}
