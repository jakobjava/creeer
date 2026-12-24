//! Rebuilding bonded compounds after a load: version 25 saves hold each crown
//! as one body (trusted after a mass check against its pieces); version 24
//! saves hold stem and branches as separate bodies — their poses are derived
//! from those bodies and merged into the one compound body here, wherever
//! the bodies were parked. One migration place, beside `migrate_saved_parts`.

use super::build::{body_for_compound, compound_mass, compound_pieces, keep_piece_hulls};
use super::*;
use creeer_math::glam::DMat3;
use std::collections::{BTreeMap, BTreeSet};

/// Where a loaded body was found.
#[derive(Clone, Copy, PartialEq)]
enum Loc {
    World,
    Returning,
    Parked,
}

impl ServerWorld {
    /// Every bonded compound is one body again (see module doc). Bonds to
    /// pieces with neither a saved pose nor a body are dropped, their wood
    /// and foliage laid at the root: a save that lost a piece must not lose
    /// its mass silently.
    pub(in crate::world) fn rebuild_compounds_after_load(&mut self) {
        let roots: Vec<EntityId> = {
            let mut roots: Vec<EntityId> = self.solids.bonds.iter().map(|b| b.stem).collect();
            roots.sort();
            roots.dedup();
            roots
        };
        for root in roots {
            self.rebuild_one_after_load(root);
        }
    }

    /// A body of entity `id` wherever the load put it (world, on its way back
    /// from parking, or parked), cloned for inspection.
    fn locate_body(&self, id: EntityId) -> Option<(Loc, Body)> {
        if let Some(idx) = self.index(id) {
            return Some((Loc::World, self.world.bodies[idx].clone()));
        }
        if let Some((body, _)) = self.returning.iter().find(|(_, t)| t.id == id) {
            return Some((Loc::Returning, body.clone()));
        }
        for island in self.parked.iter() {
            if let Some((body, _)) = island.bodies.iter().find(|(_, t)| t.id == id) {
                return Some((Loc::Parked, body.clone()));
            }
        }
        None
    }

    /// Rebuilds (or verifies) the one compound `root` after a load.
    fn rebuild_one_after_load(&mut self, root: EntityId) {
        let branch_ids: Vec<EntityId> = self
            .solids
            .bonds
            .iter()
            .filter(|b| b.stem == root)
            .map(|b| b.branch)
            .collect();
        let poses_present = branch_ids
            .iter()
            .all(|pid| self.solids.piece_pose.contains_key(pid));
        let branch_bodies: BTreeMap<EntityId, (Loc, Body)> = branch_ids
            .iter()
            .filter_map(|pid| self.locate_body(*pid).map(|found| (*pid, found)))
            .collect();
        let Some((root_loc, root_body)) = self.locate_body(root) else {
            return;
        };
        if poses_present && branch_bodies.is_empty() {
            // Version 25: the saved body is the compound. Verify its mass
            // against its pieces; rebuild in place only if they disagree.
            let pieces = compound_pieces(&self.solids, root);
            let expected = compound_mass(&self.solids, root, &pieces).map(|(m, _, _)| m);
            let actual = root_body.structure.total_mass();
            let mismatch = expected.is_none_or(|m| (actual - m).abs() > 1e-6 * m.max(1.0));
            if mismatch {
                self.rebuild_loaded_body_in_place(root, root_loc, &root_body);
            } else if root_loc == Loc::World
                && let Some(idx) = self.index(root)
            {
                let s = &self.world.bodies[idx].structure;
                self.solids
                    .prev_motion
                    .insert(root, (s.velocity[0], s.angular_velocity[0]));
            }
            // The ground under a loose compound is judged by its pieces' hulls: it must lie as
            // it did before the save (a standing tree keeps its own, `trees_rooted_body.rs`).
            if !root_body.structure.is_anchored() {
                keep_piece_hulls(&mut self.solids, &pieces);
            }
            self.refresh_compound_cache(root);
            return;
        }
        // Pieces to merge (version 24 bodies, or poses to derive): a piece
        // with neither pose nor body is laid as residue and its bond dropped.
        let mut keep_branches: Vec<EntityId> = Vec::new();
        for pid in &branch_ids {
            if self.solids.piece_pose.contains_key(pid) || branch_bodies.contains_key(pid) {
                keep_branches.push(*pid);
            }
        }
        for pid in &branch_ids {
            if !keep_branches.contains(pid) {
                self.lay_dropped_piece(*pid, root);
            }
        }
        if keep_branches.is_empty() {
            return;
        }
        // Derive missing poses from the saved bodies (each piece solid was
        // recentered at its birth, so its body node is its local origin).
        let root_pose = (
            root_body.structure.position[0],
            root_body.structure.orientation[0],
        );
        for pid in &keep_branches {
            if self.solids.piece_pose.contains_key(pid) {
                continue;
            }
            let Some((_, body)) = branch_bodies.get(pid) else {
                continue;
            };
            let rel_pos = root_pose.1.conjugate() * (body.structure.position[0] - root_pose.0);
            let rel_turn = (root_pose.1.conjugate() * body.structure.orientation[0]).normalize();
            self.solids
                .piece_pose
                .insert(*pid, (root, rel_pos, rel_turn));
        }
        // Rigid motion of the merged body from the pieces' momenta: total
        // linear momentum at the compound centre and angular momentum about
        // it, pieces' inertias turned to the world.
        let pieces_now = compound_pieces(&self.solids, root);
        let Some((_, centre_root, inertia_root)) = compound_mass(&self.solids, root, &pieces_now)
        else {
            return;
        };
        let centre_world = root_pose.0 + root_pose.1 * centre_root;
        let mut momentum = DVec3::ZERO;
        let mut angular = DVec3::ZERO;
        let mut all_asleep = root_body.sleep.asleep;
        {
            let wood = self.solids.bodies.get(&root).map_or(0.0, |s| s.mass());
            let foliage: f64 = self
                .solids
                .bonds
                .iter()
                .filter(|b| b.stem == root)
                .map(|b| b.foliage_kg)
                .sum();
            let mass = wood + foliage;
            let (_, cen, _) = self
                .solids
                .bodies
                .get(&root)
                .map_or((0.0, DVec3::ZERO, DMat3::ZERO), |s| s.mass_properties());
            let com = root_body.structure.position[0] + root_body.structure.orientation[0] * cen;
            let vel = root_body.structure.velocity[0]
                + root_body.structure.angular_velocity[0]
                    .cross(com - root_body.structure.position[0]);
            momentum += vel * mass;
            let r_world = DMat3::from_quat(root_body.structure.orientation[0]);
            let inertia_world = r_world * root_body.structure.inertia_of(0) * r_world.transpose();
            angular += (com - centre_world).cross(vel * mass)
                + inertia_world * root_body.structure.angular_velocity[0];
        }
        for pid in &keep_branches {
            let Some((_, body)) = branch_bodies.get(pid) else {
                continue;
            };
            let wood = self.solids.bodies.get(pid).map_or(0.0, |s| s.mass());
            let foliage = self
                .solids
                .bonds
                .iter()
                .find(|b| b.branch == *pid)
                .map_or(0.0, |b| b.foliage_kg);
            let (_, cen, _) = self
                .solids
                .bodies
                .get(pid)
                .map_or((0.0, DVec3::ZERO, DMat3::ZERO), |s| s.mass_properties());
            let com = body.structure.position[0] + body.structure.orientation[0] * cen;
            let vel = body.structure.velocity[0]
                + body.structure.angular_velocity[0].cross(com - body.structure.position[0]);
            momentum += vel * (wood + foliage);
            let r_world = DMat3::from_quat(body.structure.orientation[0]);
            let inertia_world = r_world * body.structure.inertia_of(0) * r_world.transpose();
            angular += (com - centre_world).cross(vel * (wood + foliage))
                + inertia_world * body.structure.angular_velocity[0];
            all_asleep &= body.sleep.asleep;
        }
        let Some((mut merged, _)) = body_for_compound(
            &mut self.solids,
            root,
            root_pose.0,
            root_pose.1,
            self.items.densities.as_ref(),
        ) else {
            return;
        };
        let total = merged.structure.total_mass();
        merged.structure.velocity[0] = momentum / total;
        let inertia_world_root = DMat3::from_quat(root_pose.1)
            * inertia_root
            * DMat3::from_quat(root_pose.1).transpose();
        if inertia_world_root.determinant().abs() > 1e-18 {
            merged.structure.angular_velocity[0] = inertia_world_root.inverse() * angular;
        }
        self.world.prepare(&mut merged);
        merged.sleep.asleep = all_asleep;
        // Remove the branch bodies wherever they were (the root's stays, its
        // slot is replaced by the merged body below — or re-parked with it).
        let branch_set: BTreeSet<EntityId> = keep_branches.iter().copied().collect();
        self.remove_loaded_bodies(&branch_set);
        match root_loc {
            Loc::World => {
                if let Some(idx) = self.index(root) {
                    let vel = merged.structure.velocity[0];
                    let spin = merged.structure.angular_velocity[0];
                    self.world.replace(idx, merged);
                    self.solids.prev_motion.insert(root, (vel, spin));
                }
            }
            Loc::Returning => {
                for entry in self.returning.iter_mut() {
                    if entry.1.id == root {
                        entry.0 = merged.clone();
                        break;
                    }
                }
            }
            Loc::Parked => self.replace_parked_body(root, merged),
        }
        self.refresh_compound_cache(root);
    }

    /// Rebuilds a verified-mismatched loaded compound body in place (its
    /// pieces and poses are saved; only the body disagrees).
    fn rebuild_loaded_body_in_place(&mut self, root: EntityId, loc: Loc, old: &Body) {
        let pieces = compound_pieces(&self.solids, root);
        let Some((_, centre, _)) = compound_mass(&self.solids, root, &pieces) else {
            return;
        };
        let turn = old.structure.orientation[0];
        let origin = old.structure.position[0] - turn * centre;
        let Some((mut body, _)) = body_for_compound(
            &mut self.solids,
            root,
            origin,
            turn,
            self.items.densities.as_ref(),
        ) else {
            return;
        };
        body.structure.velocity[0] = old.structure.velocity[0];
        body.structure.angular_velocity[0] = old.structure.angular_velocity[0];
        self.world.prepare(&mut body);
        body.sleep.asleep = old.sleep.asleep;
        match loc {
            Loc::World => {
                if let Some(idx) = self.index(root) {
                    let vel = body.structure.velocity[0];
                    let spin = body.structure.angular_velocity[0];
                    self.world.replace(idx, body);
                    self.solids.prev_motion.insert(root, (vel, spin));
                }
            }
            Loc::Returning => {
                for entry in self.returning.iter_mut() {
                    if entry.1.id == root {
                        entry.0 = body;
                        break;
                    }
                }
            }
            Loc::Parked => self.replace_parked_body(root, body),
        }
        self.refresh_compound_cache(root);
    }

    /// Lays piece `pid`'s wood and its bond's foliage at the root's place and
    /// drops the bond (a loaded piece with no pose and no body).
    fn lay_dropped_piece(&mut self, pid: EntityId, root: EntityId) {
        let at = self
            .locate_body(root)
            .map_or(DVec3::ZERO, |(_, b)| b.structure.position[0]);
        if let Some(solid) = self.solids.bodies.remove(&pid) {
            let comp = self.composition_of(&solid);
            self.lay_chips_composition(&comp, solid.density, solid.mass(), at);
        }
        if let Some(bond) = self.solids.bonds.iter().find(|b| b.branch == pid).cloned() {
            let (material, density) = self
                .solids
                .bodies
                .get(&root)
                .map_or_else(|| (String::new(), 0.0), |s| (s.material.clone(), s.density));
            self.lay_foliage(&material, density, bond.foliage_kg, at);
        }
        self.solids.bonds.retain(|b| b.branch != pid);
        self.solids.piece_pose.remove(&pid);
        self.solids.foliage.remove(&pid);
    }

    /// Removes the bodies of `ids` from the world, the returning queue and
    /// the parked islands (their entities leave the world's rolls).
    fn remove_loaded_bodies(&mut self, ids: &BTreeSet<EntityId>) {
        let mut world_ids: Vec<usize> = ids.iter().filter_map(|id| self.index(*id)).collect();
        world_ids.sort_unstable();
        if !world_ids.is_empty() {
            let map = self.world.retain_bodies(|i, _| !world_ids.contains(&i));
            self.surroundings.retain(&map);
            (self.ids, self.players) = (kept(&map, &self.ids), kept(&map, &self.players));
            self.reindex();
        }
        self.returning.retain(|(_, t)| !ids.contains(&t.id));
        let keys: Vec<u64> = {
            let mut keys: Vec<u64> = Vec::new();
            for id in ids {
                if let Some(key) = self.parked.find(|t| t.id == *id)
                    && !keys.contains(&key)
                {
                    keys.push(key);
                }
            }
            keys
        };
        for key in keys {
            if let Some(island) = self.parked.take(key) {
                let kept_bodies: Vec<(Body, super::regions::Tag)> = island
                    .bodies
                    .into_iter()
                    .filter(|(_, t)| !ids.contains(&t.id))
                    .collect();
                if !kept_bodies.is_empty() {
                    self.parked.park(creeer_sim::lod::Island::new(kept_bodies));
                }
            }
        }
    }

    /// Replaces parked `root`'s body with `body` in its island.
    fn replace_parked_body(&mut self, root: EntityId, body: Body) {
        let Some(key) = self.parked.find(|t| t.id == root) else {
            return;
        };
        let Some(mut island) = self.parked.take(key) else {
            return;
        };
        for entry in island.bodies.iter_mut() {
            if entry.1.id == root {
                entry.0 = body.clone();
            }
        }
        self.parked.park(island);
    }
}
