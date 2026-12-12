//! Committing a bonded piece of a compound crown: the mutated piece is
//! re-stood inside its one body (a carve), or the compound parts where the
//! piece parted (a severed stem sends each branch with the fragment holding
//! its node; a parted branch keeps its bond on the stub and the outer piece
//! becomes a free solid). Mass never leaves the ledger: carved volume was
//! chipped by the caller, severed foliage is laid, dust-scale fragments are
//! laid as chips where they were.

use super::build::body_for_compound;
use super::*;
use std::collections::BTreeMap;

/// A fragment at or below this mass (kg) is dust: no body is built for it
/// (the same floor `body_for_solid` has always used).
const DUST_KG: f64 = 1e-4;

impl ServerWorld {
    /// Commits mutated piece `pid` of a compound (see `commit_solid`).
    pub(in crate::world) fn commit_solid_compound(&mut self, pid: EntityId, solid: SolidBody) -> usize {
        let root = self.compound_root_of(pid);
        let Some(snap) = self.compound_snapshot(root) else {
            return 0;
        };
        // Every piece's world pose before the mutation: material-fixed
        // anchors for lays and spawns below.
        let mut poses_before: BTreeMap<EntityId, (DVec3, DQuat)> = BTreeMap::new();
        for (id, _, _) in super::build::compound_pieces(&self.solids, root) {
            if let Some(p) = self.piece_world_pose(id) {
                poses_before.insert(id, p);
            }
        }
        let law = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law(&solid.material));
        let frags = solid.components_with_law(law.as_ref());
        if frags.is_empty() {
            self.drop_compound_piece(pid, root, &poses_before, snap);
            return 0;
        }
        if pid == root {
            self.commit_root_pieces(root, frags, snap, &poses_before)
        } else {
            self.commit_branch_pieces(pid, root, frags, snap, &poses_before)
        }
    }

    /// Piece `pid` was annihilated by the cut (no cells left): sever its bond
    /// (branch) or its whole compound (root), laying the foliage where the
    /// pieces stand, and re-stand what remains.
    fn drop_compound_piece(
        &mut self,
        pid: EntityId,
        root: EntityId,
        poses_before: &BTreeMap<EntityId, (DVec3, DQuat)>,
        snap: (DVec3, DQuat, DVec3, DVec3, DVec3),
    ) {
        if pid == root {
            self.drop_compound_root(root, poses_before, snap);
            return;
        }
        let Some(bi) = self.solids.bonds.iter().position(|b| b.branch == pid) else {
            return;
        };
        let bond = self.solids.bonds.remove(bi);
        self.lay_bond_foliage(&bond, poses_before);
        self.solids.bodies.remove(&pid);
        self.solids.piece_pose.remove(&pid);
        self.solids.foliage.remove(&pid);
        self.rebuild_compound_body(root, snap);
    }

    /// The root piece was annihilated: every branch becomes a free solid with
    /// its foliage laid, the hinge goes, and the root entity is removed.
    fn drop_compound_root(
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

    /// Lays a bond's foliage at its branch piece's centre of mass (world,
    /// from the pose captured before the mutation that severs it).
    fn lay_bond_foliage(&mut self, bond: &NodeBond, poses_before: &BTreeMap<EntityId, (DVec3, DQuat)>) {
        let Some(solid) = self.solids.bodies.get(&bond.branch).cloned() else {
            return;
        };
        let Some(&(origin, turn)) = poses_before.get(&bond.branch) else {
            return;
        };
        let (_, cen, _) = solid.mass_properties();
        self.lay_foliage(&solid.material, solid.density, bond.foliage_kg, origin + turn * cen);
    }

    /// Spawns severed piece `pid` as its own single solid entity at its
    /// captured world pose, under a fresh entity id (renaming its solid id),
    /// carrying the compound's rigid motion at its origin. Its wood mass
    /// becomes dust chips instead when it is too light for a body.
    pub(in crate::world) fn spawn_severed_piece(
        &mut self,
        pid: EntityId,
        pose: (DVec3, DQuat),
        motion: (DVec3, DQuat, DVec3, DVec3, DVec3),
    ) -> Option<EntityId> {
        let (_, _, old_pos, vel, spin) = motion;
        let former_root = self.compound_root_of(pid);
        let solid = self.solids.bodies.remove(&pid)?;
        let seed = self.solids.foliage.remove(&pid);
        self.solids.piece_pose.remove(&pid);
        let new_id = self.alloc_id();
        let Some(mut body) = body_for_solid(&solid, pose.0, pose.1, self.items.densities.as_ref())
        else {
            self.lay_chips(&solid.material, solid.density, solid.mass(), pose.0);
            return None;
        };
        body.structure.velocity[0] = vel + spin.cross(pose.0 - old_pos);
        body.structure.angular_velocity[0] = spin;
        body.solver.reset_history(&body.structure);
        self.add_unlifted_with_id(body, new_id);
        // The piece's base was born embedded in its stem's surface: let the
        // two pass until they separate (the penetration would otherwise
        // eject the piece at spawn).
        if former_root != pid
            && let (Some(a), Some(b)) = (self.index(new_id), self.index(former_root))
        {
            self.world.let_pass(a, b);
        }
        self.solids.bodies.insert(new_id, solid);
        if let Some(seed) = seed {
            self.solids.foliage.insert(new_id, seed);
        }
        self.changed.push(new_id);
        self.world.wake_near(pose.0, 1.0);
        Some(new_id)
    }

    /// Removes the hinge joint on `root`'s body, if one stands there.
    fn remove_hinge_joint(&mut self, root: EntityId) {
        let Some(idx) = self.index(root) else {
            return;
        };
        while let Some(k) = (self.world.joints().iter())
            .position(|j| j.a.0 == idx && j.b.is_none())
        {
            self.world.remove_joint(k);
        }
    }

    /// A branch piece was struck: carve it in place, or part it — the stub
    /// (holding the bond's junction) stays in the compound with the bond's
    /// remaining foliage, outer pieces become free solids carrying their
    /// wood-mass share of the foliage away as laid Bulk.
    fn commit_branch_pieces(
        &mut self,
        pid: EntityId,
        root: EntityId,
        mut frags: Vec<SolidBody>,
        snap: (DVec3, DQuat, DVec3, DVec3, DVec3),
        poses_before: &BTreeMap<EntityId, (DVec3, DQuat)>,
    ) -> usize {
        let Some(bi) = self.solids.bonds.iter().position(|b| b.branch == pid) else {
            return 0;
        };
        let bond = self.solids.bonds[bi].clone();
        let (rel_pos, rel_turn) = match self.solids.piece_pose.get(&pid) {
            Some((_, pos, turn)) => (*pos, *turn),
            None => return 0,
        };
        let (piece_origin, piece_turn) = poses_before
            .get(&pid)
            .copied()
            .unwrap_or((snap.2, snap.1));
        if frags.len() == 1 {
            let mut frag = frags.pop().unwrap();
            let shift = frag.recenter();
            self.solids.bodies.insert(pid, frag);
            if let Some(e) = self.solids.piece_pose.get_mut(&pid) {
                e.1 = rel_pos + rel_turn * shift;
            }
            self.solids.bonds[bi].branch_local -= shift;
            if !self.rebuild_compound_body(root, snap) {
                self.drop_compound_piece(pid, root, poses_before, snap);
                return 0;
            }
            self.world.wake_near(piece_origin, 1.2);
            return 1;
        }
        // Parted: the stub holds the junction anchor.
        let frag_info: Vec<(Vec<DVec3>, f64)> = frags
            .iter()
            .map(|f| (f.cells().iter().map(|c| c.centroid).collect(), f.mass()))
            .collect();
        let stub = containing(&frag_info, bond.branch_local);
        let total_wood: f64 = frag_info.iter().map(|(_, m)| *m).sum();
        let (material, density) = (
            frags[0].material.clone(),
            frags[0].density,
        );
        let seed = self.solids.foliage.get(&pid).copied();
        let mut spawned = 0usize;
        let mut laid_kg = 0.0;
        // Outer pieces first (the stub is index `stub` in `frags`).
        let mut stub_frag: Option<SolidBody> = None;
        let mut stub_shift = DVec3::ZERO;
        for (oi, mut frag) in frags.into_iter().enumerate() {
            let shift = frag.recenter();
            if oi == stub {
                stub_shift = shift;
                stub_frag = Some(frag);
                continue;
            }
            let frag_origin = piece_origin + piece_turn * shift;
            let share = if total_wood > 0.0 {
                bond.foliage_kg * frag_info[oi].1 / total_wood
            } else {
                0.0
            };
            self.lay_foliage(&material, density, share, frag_origin);
            laid_kg += share;
            if frag.mass() <= DUST_KG {
                self.lay_chips(&material, density, frag.mass(), frag_origin);
                continue;
            }
            let new_id = self.alloc_id();
            let Some(mut body) =
                body_for_solid(&frag, frag_origin, piece_turn, self.items.densities.as_ref())
            else {
                self.lay_chips(&material, density, frag.mass(), frag_origin);
                continue;
            };
            body.structure.velocity[0] = snap.3 + snap.4.cross(frag_origin - snap.2);
            body.structure.angular_velocity[0] = snap.4;
            body.solver.reset_history(&body.structure);
            self.add_unlifted_with_id(body, new_id);
            self.solids.bodies.insert(new_id, frag);
            if let Some(seed) = seed {
                self.solids.foliage.insert(new_id, seed);
            }
            spawned += 1;
        }
        let stub_alive = stub_frag.as_ref().is_some_and(|f| f.mass() > DUST_KG);
        if stub_alive {
            let stub = stub_frag.unwrap();
            self.solids.bodies.insert(pid, stub);
            if let Some(e) = self.solids.piece_pose.get_mut(&pid) {
                e.1 = rel_pos + rel_turn * stub_shift;
            }
            self.solids.bonds[bi].branch_local -= stub_shift;
            self.solids.bonds[bi].foliage_kg = (bond.foliage_kg - laid_kg).max(0.0);
            if self.rebuild_compound_body(root, snap) {
                spawned += 1;
            }
        } else {
            // The stub is dust: the bond severs outright, its remaining
            // foliage laid at the stem, the stub's dust laid where it was.
            if let Some(stub) = stub_frag {
                self.lay_chips(
                    &material,
                    density,
                    stub.mass(),
                    piece_origin + piece_turn * stub_shift,
                );
            }
            let mut bond_now = self.solids.bonds[bi].clone();
            bond_now.foliage_kg = (bond_now.foliage_kg - laid_kg).max(0.0);
            self.lay_bond_foliage(&bond_now, poses_before);
            self.solids.bonds.retain(|b| b.branch != pid);
            self.solids.bodies.remove(&pid);
            self.solids.piece_pose.remove(&pid);
            self.rebuild_compound_body(root, snap);
        }
        self.world.wake_near(piece_origin, 1.2);
        spawned
    }

    /// The stem (root) piece was struck: it may have parted. Each fragment is
    /// the root of the compound of branches whose nodes it holds; the hinge
    /// follows the fragment holding its pivot.
    fn commit_root_pieces(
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
        let stem_tree = self.solids.stems.get(&root).copied();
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
            // The root frame moved by the recentring: the new root origin is
            // the old one shifted along the root turn.
            let snap2 = (root_origin + root_turn * shift, root_turn, old_pos, vel, spin);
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
        self.solids.bonds.retain(|b| !severed_branches.contains(&b.branch));
        for pid in &severed_branches {
            self.solids.piece_pose.remove(pid);
        }
        for (pid, e) in self.solids.piece_pose.iter_mut() {
            if e.0 == root && let Some(&fi) = assignments.get(pid) {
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
                self.lay_chips(
                    &frag.material,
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
        // Build each fragment's compound. Fragment 0 keeps the old body slot;
        // the rest are new entities under their fragment solid ids.
        let mut built = 0usize;
        let root_alive = alive[0];
        if root_alive {
            let snap2 = (root_origin + root_turn * shifts[0], root_turn, old_pos, vel, spin);
            if self.rebuild_compound_body(root, snap2) {
                built += 1;
            }
        }
        for fi in 1..frag_pids.len() {
            if !alive[fi] {
                continue;
            }
            let origin = root_origin + root_turn * shifts[fi];
            let Some((mut body, _)) = body_for_compound(
                &self.solids,
                frag_pids[fi],
                origin,
                root_turn,
                self.items.densities.as_ref(),
            ) else {
                continue;
            };
            body.structure.velocity[0] =
                vel + spin.cross(body.structure.position[0] - old_pos);
            body.structure.angular_velocity[0] = spin;
            body.solver.reset_history(&body.structure);
            self.add_unlifted_with_id(body, frag_pids[fi]);
            self.refresh_compound_cache(frag_pids[fi]);
            self.solids.prev_motion.insert(
                frag_pids[fi],
                (self.world.bodies[self.index(frag_pids[fi]).expect("just added")].structure.velocity[0], spin),
            );
            self.changed.push(frag_pids[fi]);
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
        self.world.wake_near(old_pos, 2.0);
        built
    }
}

/// The fragment whose cells lie closest to `anchor` (old piece frame, before
/// recentring): where a bond's node, a hinge pivot, a junction sits now.
fn containing(frag_info: &[(Vec<DVec3>, f64)], anchor: DVec3) -> usize {
    let mut best = 0usize;
    let mut best_d = f64::INFINITY;
    for (fi, (centroids, _)) in frag_info.iter().enumerate() {
        let d = centroids
            .iter()
            .map(|c| (c - anchor).length_squared())
            .fold(f64::INFINITY, f64::min);
        if d < best_d {
            best_d = d;
            best = fi;
        }
    }
    best
}
