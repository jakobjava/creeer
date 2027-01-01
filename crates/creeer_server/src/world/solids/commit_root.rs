//! Committing the root (stem) piece of a compound crown (split from
//! `commit_compound.rs` for the 400-line rule): the stem may part, sending
//! each branch with the fragment holding its node.

use super::commit_compound::{DUST_KG, containing};
use super::*;
use std::collections::BTreeMap;

impl ServerWorld {
    /// The root piece was annihilated: every branch becomes a free solid with
    /// its foliage laid, the hinge goes, and the root entity is removed.
    pub(super) fn drop_compound_root(
        &mut self,
        root: EntityId,
        poses_before: &BTreeMap<EntityId, (DVec3, DQuat)>,
        snap: (DVec3, DQuat, DVec3, DVec3, DVec3),
    ) {
        let bonds: Vec<NodeBond> = self
            .solids
            .bonds
            .iter()
            .filter(|b| b.stem == root)
            .cloned()
            .collect();
        self.solids.bonds.retain(|b| b.stem != root);
        for bond in &bonds {
            self.lay_bond_foliage(bond, poses_before);
            if let Some(pose) = poses_before.get(&bond.branch).copied() {
                self.spawn_severed_piece(bond.branch, pose, snap);
            }
        }
        self.remove_hinge_joint(root);
        self.trees.hinged.remove(&root);
        self.trees.hinged_pivots.remove(&root);
        self.trees.hinged_strength.remove(&root);
        self.solids.bodies.remove(&root);
        self.remove_entity(root);
    }

    /// The stem (root) piece was struck: it may have parted. Each fragment is
    /// the root of the compound of branches whose nodes it holds; the hinge
    /// follows the fragment holding its pivot.
    pub(super) fn commit_root_pieces(
        &mut self,
        root: EntityId,
        mut frags: Vec<SolidBody>,
        snap: (DVec3, DQuat, DVec3, DVec3, DVec3),
        poses_before: &BTreeMap<EntityId, (DVec3, DQuat)>,
    ) -> usize {
        let (root_origin, root_turn, old_pos, vel, spin) = snap;
        let hinge = self.trees.hinged_pivots.remove(&root);
        let hinge_strength = self.trees.hinged_strength.remove(&root);
        if hinge.is_some() {
            self.trees.hinged.remove(&root);
        }
        let rooted_anchor = self.trees.rooted_anchors.remove(&root);
        let stem_tree = self.solids.stems.get(&root).copied();
        // The heaviest part keeps the id and the body: a splinter that took them left the trunk's
        // body behind with nothing in it to see or strike.
        frags.sort_by(|a, b| b.mass().total_cmp(&a.mass()));
        let frag_info: Vec<(Vec<DVec3>, f64)> = frags
            .iter()
            .map(|f| (f.cells().iter().map(|c| c.centroid).collect(), f.mass()))
            .collect();
        let mut shifts: Vec<DVec3> = Vec::with_capacity(frags.len());
        for frag in &mut frags {
            shifts.push(frag.recenter());
        }
        if frags.len() == 1 {
            let frag = frags.pop().unwrap();
            let shift = shifts[0];
            self.solids.bodies.insert(root, frag);
            for e in self.solids.piece_pose.values_mut() {
                if e.0 == root {
                    e.1 -= shift;
                }
            }
            for bond in self.solids.bonds.iter_mut().filter(|b| b.stem == root) {
                bond.stem_local -= shift;
            }
            if let Some((pivot, across)) = hinge {
                self.trees
                    .hinged_pivots
                    .insert(root, (pivot - shift, across));
                self.trees.hinged.insert(root);
                if let Some(s) = hinge_strength {
                    self.trees.hinged_strength.insert(root, s);
                }
            }
            if let Some(anchor) = rooted_anchor {
                self.trees.rooted_anchors.insert(root, anchor - shift);
            }
            // The root frame moved by the recentring: the new root origin is
            // the old one shifted along the root turn.
            let snap2 = (
                root_origin + root_turn * shift,
                root_turn,
                old_pos,
                vel,
                spin,
            );
            if !self.rebuild_compound_body(root, snap2) {
                self.drop_compound_root(root, poses_before, snap);
                return 0;
            }
            self.world.wake_near(old_pos, 1.2);
            return 1;
        }
        // Parted into several stem fragments.
        let holders: Vec<EntityId> = self
            .carrying
            .iter()
            .filter(|(_, c)| c.load == root)
            .map(|(&av, _)| av)
            .collect();
        for av in holders {
            self.let_go(av);
        }
        let mut frag_pids: Vec<EntityId> = vec![root];
        for _ in 1..frags.len() {
            frag_pids.push(self.alloc_id());
        }
        // Assign each bond to the fragment holding its node (or sever it when
        // that fragment is dust), rebasing poses into the fragment's frame.
        let mut severed: Vec<NodeBond> = Vec::new();
        let mut assignments: BTreeMap<EntityId, usize> = BTreeMap::new();
        for bond in self.solids.bonds.iter().filter(|b| b.stem == root) {
            let fi = containing(&frag_info, bond.stem_local);
            assignments.insert(bond.branch, fi);
            if frag_info[fi].1 <= DUST_KG {
                severed.push(bond.clone());
            }
        }
        let severed_branches: std::collections::BTreeSet<EntityId> =
            severed.iter().map(|b| b.branch).collect();
        for bond in self.solids.bonds.iter_mut().filter(|b| b.stem == root) {
            let fi = assignments[&bond.branch];
            if severed_branches.contains(&bond.branch) {
                continue;
            }
            bond.stem = frag_pids[fi];
            bond.stem_local -= shifts[fi];
        }
        self.solids
            .bonds
            .retain(|b| !severed_branches.contains(&b.branch));
        for pid in &severed_branches {
            self.solids.piece_pose.remove(pid);
        }
        for (pid, e) in self.solids.piece_pose.iter_mut() {
            if e.0 == root
                && let Some(&fi) = assignments.get(pid)
            {
                e.0 = frag_pids[fi];
                e.1 -= shifts[fi];
            }
        }
        // Solids: the root entry becomes fragment 0's; dust fragments lay chips.
        self.solids.bodies.remove(&root);
        let mut alive: Vec<bool> = Vec::with_capacity(frags.len());
        for (fi, frag) in frags.into_iter().enumerate() {
            let is_alive = frag_info[fi].1 > DUST_KG;
            alive.push(is_alive);
            if is_alive {
                self.solids.bodies.insert(frag_pids[fi], frag);
                if let Some(tree) = stem_tree {
                    self.solids.stems.insert(frag_pids[fi], tree);
                }
            } else {
                self.lay_chips_composition(
                    &self.composition_of(&frag),
                    frag.density,
                    frag.mass(),
                    root_origin + root_turn * shifts[fi],
                );
            }
        }
        // Severed branches become free solids (foliage laid at their centres).
        for bond in &severed {
            self.lay_bond_foliage(bond, poses_before);
            if let Some(pose) = poses_before.get(&bond.branch).copied() {
                self.spawn_severed_piece(bond.branch, pose, snap);
            }
        }
        // Hinge follows the fragment holding its pivot.
        let hinge_frag = hinge.map(|(pivot, across)| {
            let fi = containing(&frag_info, pivot);
            (fi, pivot, across)
        });
        if let Some((fi, pivot, across)) = hinge_frag {
            if alive[fi] {
                self.trees
                    .hinged_pivots
                    .insert(frag_pids[fi], (pivot - shifts[fi], across));
                self.trees.hinged.insert(frag_pids[fi]);
                if let Some(s) = hinge_strength {
                    self.trees.hinged_strength.insert(frag_pids[fi], s);
                }
                if frag_pids[fi] != root {
                    self.remove_hinge_joint(root);
                }
            } else {
                self.remove_hinge_joint(root);
            }
        }
        // The rooted anchor follows the fragment holding the tree's foot.
        let anchor_frag = rooted_anchor.map(|anchor| (containing(&frag_info, anchor), anchor));
        if let Some((fi, anchor)) = anchor_frag
            && alive[fi]
        {
            self.trees
                .rooted_anchors
                .insert(frag_pids[fi], anchor - shifts[fi]);
            if let Some(tid) = stem_tree
                && self.trees.rooted.get(&tid) == Some(&root)
            {
                self.trees.rooted.insert(tid, frag_pids[fi]);
            }
            if fi != 0 {
                self.unclamp_rooted_body(root);
            }
        } else if rooted_anchor.is_some()
            && let Some(tid) = stem_tree
            && self.trees.rooted.get(&tid) == Some(&root)
        {
            self.trees.rooted.remove(&tid);
        }
        // Build each fragment's compound. Fragment 0 keeps the old body slot;
        // the rest are new entities under their fragment solid ids.
        let mut built = 0usize;
        let root_alive = alive[0];
        if root_alive {
            let snap2 = (
                root_origin + root_turn * shifts[0],
                root_turn,
                old_pos,
                vel,
                spin,
            );
            if self.rebuild_compound_body(root, snap2) {
                built += 1;
            } else {
                // (Nothing of it heavy enough for a body: it lies as chips, its body with it.)
                self.lay_compound_residue(root, root_origin + root_turn * shifts[0]);
                self.remove_entity(root);
            }
        }
        for fi in 1..frag_pids.len() {
            if !alive[fi] {
                continue;
            }
            let origin = root_origin + root_turn * shifts[fi];
            let Some((mut body, _)) = body_for_compound(
                &mut self.solids,
                frag_pids[fi],
                origin,
                root_turn,
                self.items.densities.as_ref(),
            ) else {
                self.lay_compound_residue(frag_pids[fi], origin);
                continue;
            };
            body.structure.velocity[0] = vel + spin.cross(body.structure.position[0] - old_pos);
            body.structure.angular_velocity[0] = spin;
            body.solver.reset_history(&body.structure);
            self.add_unlifted_with_id(body, frag_pids[fi]);
            self.refresh_compound_cache(frag_pids[fi]);
            if anchor_frag.is_some_and(|(afi, _)| afi == fi) {
                self.clamp_rooted_body(frag_pids[fi]);
            }
            self.solids.prev_motion.insert(
                frag_pids[fi],
                (
                    self.world.bodies[self.index(frag_pids[fi]).expect("just added")]
                        .structure
                        .velocity[0],
                    spin,
                ),
            );
            self.changed.push(frag_pids[fi]);
            self.mark_compound_dirty(frag_pids[fi]);
            built += 1;
        }
        if !root_alive {
            // Fragment 0 was dust: its branches were severed above; the root
            // entity itself goes.
            self.remove_entity(root);
        }
        // A hinge that moved to a fragment needs its joint on that body.
        if let Some((fi, pivot, across)) = hinge_frag
            && alive[fi]
            && frag_pids[fi] != root
            && let Some(fidx) = self.index(frag_pids[fi])
        {
            let at = root_origin + root_turn * pivot;
            let joint = Joint::new(
                &self.world,
                ((fidx, 0), None),
                (at, root_turn * across, root_turn * DVec3::Z),
                JointKind::Hinge { range: None },
            );
            self.world.join(joint);
        }
        self.solids.bonds.sort_by_key(|b| (b.stem, b.branch));
        self.re_point_fastener_ties(
            root,
            &frag_info,
            &shifts,
            &frag_pids,
            root_origin,
            root_turn,
        );
        self.world.wake_near(old_pos, 2.0);
        built
    }
}

impl ServerWorld {
    /// Fastenings tied to rooted `root`'s body follow the fragment holding their anchor through
    /// a strike-commit sever (GS-12): fragment 0 keeps the old body slot, the others take their
    /// fragment's new body; an anchor in dust lays nothing (the fragment's chips carry it).
    fn re_point_fastener_ties(
        &mut self,
        root: EntityId,
        frag_info: &[(Vec<DVec3>, f64)],
        shifts: &[DVec3],
        frag_pids: &[EntityId],
        root_origin: DVec3,
        root_turn: creeer_math::glam::DQuat,
    ) {
        let Some(root_i) = self.index(root) else {
            return;
        };
        let count = self.world.joints().len();
        let mut hits: Vec<(usize, DVec3)> = Vec::new();
        for k in 0..count {
            let j = &self.world.joints()[k];
            let root_side_a = j.a.0 == root_i;
            let root_side_b = j.b.is_some_and(|(b, _)| b == root_i);
            if !root_side_a && !root_side_b {
                continue;
            }
            let (part_i, part_node, at_side_a) = if root_side_a {
                match j.b {
                    Some((i, n)) => (i, n, false),
                    None => continue,
                }
            } else {
                (j.a.0, j.a.1, true)
            };
            let Some(body) = self.world.bodies.get(part_i) else {
                continue;
            };
            let s = &body.structure;
            let q = s.orientation[part_node];
            let local = if at_side_a { j.at_a } else { j.at_b };
            let anchor = s.position[part_node] + q * local;
            hits.push((k, anchor));
        }
        for (k, anchor) in hits {
            let j = &self.world.joints()[k];
            let root_side_a = j.a.0 == root_i;
            let root_node = if root_side_a {
                j.a.1
            } else {
                j.b.map_or(0, |(_, n)| n)
            };
            let anchor_local = root_turn.conjugate() * (anchor - root_origin);
            let fi = containing(frag_info, anchor_local);
            if fi == 0 {
                continue;
            }
            let target = frag_pids[fi];
            let Some(ti) = self.index(target) else {
                continue;
            };
            let origin = root_origin + root_turn * shifts[fi];
            let local_at = root_turn.conjugate() * (anchor - origin);
            let frame = root_turn.conjugate();
            let jm = self.world.joint_mut(k);
            if root_side_a {
                jm.a = (ti, root_node);
                jm.at_a = local_at;
                jm.frame_a = frame;
            } else {
                jm.b = Some((ti, root_node));
                jm.at_b = local_at;
                jm.frame_b = frame;
            }
            jm.multipliers = creeer_physics::world::joint::Multipliers::default();
            jm.applied = creeer_physics::world::joint::Applied(DVec3::ZERO);
        }
    }
}
