//! Committing a bonded piece of a compound crown: the mutated piece is
//! re-stood inside its one body (a carve), or the compound parts where the
//! piece parted (a severed stem sends each branch with the fragment holding
//! its node; a parted branch keeps its bond on the stub and the outer piece
//! becomes a free solid). Mass never leaves the ledger: carved volume was
//! chipped by the caller, severed foliage is laid, dust-scale fragments are
//! laid as chips where they were.

use super::*;
use std::collections::BTreeMap;

/// A fragment at or below this mass (kg) is dust: no body is built for it
/// (the same floor `body_for_solid` has always used).
pub(super) const DUST_KG: f64 = 1e-4;

impl ServerWorld {
    /// Commits mutated piece `pid` of a compound (see `commit_solid`).
    pub(in crate::world) fn commit_solid_compound(
        &mut self,
        pid: EntityId,
        solid: SolidBody,
    ) -> usize {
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
            .and_then(|d| d.law_for_solid(&solid));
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
        self.solids.piece_hulls.remove(&pid);
        self.solids.foliage.remove(&pid);
        self.rebuild_compound_body(root, snap);
    }

    /// Lays a bond's foliage at its branch piece's centre of mass (world,
    /// from the pose captured before the mutation that severs it).
    pub(super) fn lay_bond_foliage(
        &mut self,
        bond: &NodeBond,
        poses_before: &BTreeMap<EntityId, (DVec3, DQuat)>,
    ) {
        let Some(solid) = self.solids.bodies.get(&bond.branch).cloned() else {
            return;
        };
        let Some(&(origin, turn)) = poses_before.get(&bond.branch) else {
            return;
        };
        let (_, cen, _) = solid.mass_properties();
        self.lay_foliage(
            &solid.material,
            solid.density,
            bond.foliage_kg,
            origin + turn * cen,
        );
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
        self.solids.piece_hulls.remove(&pid);
        let new_id = self.alloc_id();
        let cap = if former_root != pid {
            PIECE_HULLS
        } else {
            creeer_sim::solid::MAX_PHYSICS_HULLS
        };
        let Some(mut body) =
            body_for_solid_capped(&solid, pose.0, pose.1, self.items.densities.as_ref(), cap)
        else {
            let comp = self.composition_of(&solid);
            self.lay_chips_composition(&comp, solid.density, solid.mass(), pose.0);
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
        self.mark_compound_dirty(new_id);
        self.world.wake_near(pose.0, 1.0);
        Some(new_id)
    }

    /// Removes the hinge joint on `root`'s body, if one stands there.
    pub(super) fn remove_hinge_joint(&mut self, root: EntityId) {
        let Some(idx) = self.index(root) else {
            return;
        };
        while let Some(k) = (self.world.joints().iter()).position(|j| j.a.0 == idx && j.b.is_none())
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
        let (piece_origin, piece_turn) =
            poses_before.get(&pid).copied().unwrap_or((snap.2, snap.1));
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
        let (material, density) = (frags[0].material.clone(), frags[0].density);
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
                self.lay_chips_composition(
                    &self.composition_of(&frag),
                    density,
                    frag.mass(),
                    frag_origin,
                );
                continue;
            }
            let new_id = self.alloc_id();
            // The per-piece hull cap it was born under, as in
            // `spawn_severed_piece`: a freed piece must not multiply its
            // hull count at severance (build.rs `PIECE_HULLS`).
            let Some(mut body) = body_for_solid_capped(
                &frag,
                frag_origin,
                piece_turn,
                self.items.densities.as_ref(),
                PIECE_HULLS,
            ) else {
                self.lay_chips_composition(
                    &self.composition_of(&frag),
                    density,
                    frag.mass(),
                    frag_origin,
                );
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
                let comp = self.composition_of(&stub);
                self.lay_chips_composition(
                    &comp,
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
}

/// The fragment whose cells lie closest to `anchor` (old piece frame, before
/// recentring): where a bond's node, a hinge pivot, a junction sits now.
pub(super) fn containing(frag_info: &[(Vec<DVec3>, f64)], anchor: DVec3) -> usize {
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
