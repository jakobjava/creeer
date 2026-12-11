//! Committing solid edits (split from `solids.rs` for the 400-line rule): the one
//! commit every caller shares — body rebuild, fragment spawn, and node-bond remap.

use super::*;

impl ServerWorld {
    /// Lays `kg` of foliage (as loose `Bulk` of the branch's wood matter) at `at`: what a
    /// severed branch piece carries away with it, mass conserved from its node bond.
    pub(in crate::world) fn lay_foliage(&mut self, material: &str, density: f64, kg: f64, at: DVec3) {
        if !(kg > 1e-12) {
            return;
        }
        let bulk = Bulk {
            mass: kg,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: 0.03,
            bulk_density: 0.35 * density,
        };
        let up = character::plumb(&self.world, at);
        self.lay(
            Item::Bulk(bulk),
            at,
            DQuat::from_rotation_arc(DVec3::Z, up),
        );
    }

    /// Re-joins `bond`'s two bodies with a rigid ball joint at the bond's stem anchor
    /// (as they stand now), removing any joint already between them. The joint's point
    /// force is what the load path judges the bond by (`trees::sever_overloaded_bonds`).
    pub(in crate::world) fn rejoin_bond(&mut self, bond: &NodeBond) {
        let (Some(si), Some(bi)) = (self.index(bond.stem), self.index(bond.branch)) else {
            return;
        };
        while let Some(k) = (self.world.joints().iter()).position(|j| {
            (j.a.0 == si && j.b == Some((bi, 0))) || (j.a.0 == bi && j.b == Some((si, 0)))
        }) {
            self.world.remove_joint(k);
        }
        let (at, bturn) = {
            let ss = &self.world.bodies[si].structure;
            let bs = &self.world.bodies[bi].structure;
            (
                ss.position[0] + ss.orientation[0] * bond.stem_local,
                bs.orientation[0],
            )
        };
        let joint = Joint::new(
            &self.world,
            ((si, 0), Some((bi, 0))),
            (at, bturn * DVec3::Z, bturn * DVec3::X),
            JointKind::Ball {
                cone: Some(0.0),
                twist: Some((0.0, 0.0)),
            },
        );
        self.world.join(joint);
    }

    /// Commits a mutated `SolidBody` in place or severed; applied `cut` told as one message (rule e).
    /// Node bonds follow their anchors: a commit that recentres a body shifts its anchors
    /// with it, a split sends each bond with the fragment holding its anchor, and a branch
    /// parted mid-length lays the outer piece's share of its foliage where it falls.
    pub(in crate::world) fn commit_solid(
        &mut self,
        id: EntityId,
        solid: SolidBody,
        cut: Option<SolidCut>,
    ) -> usize {
        let Some(idx) = self.index(id) else {
            return 0;
        };
        let was_solid = self.solids.bodies.contains_key(&id);
        // Commit makes a staged promotion real: apply its alignment about
        // the body origin, drop superseded registry entries (C6).
        let align = self
            .solids
            .pending
            .remove(&id)
            .map_or(DQuat::IDENTITY, |(_, align)| align);
        self.finish_promotion(id);
        let s = &self.world.bodies[idx].structure;
        let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
        let (vel, spin) = (s.velocity[0], s.angular_velocity[0]);

        // Bonds, stem tag and hinge pivot involving `id`, taken out now (removal below
        // would drop them) and reinserted remapped to the new frame(s).
        let mut bonds: Vec<NodeBond> = Vec::new();
        self.solids.bonds.retain(|b| {
            if b.stem == id || b.branch == id {
                bonds.push(b.clone());
                false
            } else {
                true
            }
        });
        let stem_tree = self.solids.stems.remove(&id);
        let hinge = self.trees.hinged_pivots.remove(&id);

        // Components read bonds (ADR-0059); without pack data the same
        // derivation runs topology-only (no invented strengths, LAWS 2).
        let law = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law(&solid.material));
        let mut parts = solid.components_with_law(law.as_ref());
        if parts.is_empty() {
            self.remove_entity(id);
            return 0;
        }
        if parts.len() == 1 {
            let mut single = parts.pop().unwrap();
            let wood_mass = single.mass();
            let shift = single.recenter();
            let new_pos = pos + turn * shift;
            if let Some(mut body) =
                body_for_solid(&single, new_pos, turn, self.items.densities.as_ref())
            {
                body.structure.velocity[0] = vel + spin.cross(new_pos - pos);
                body.structure.angular_velocity[0] = spin;
                body.solver.reset_history(&body.structure);
                self.world.bodies[idx] = body;
                match cut {
                    Some(c) if was_solid => {
                        let revision = single.revision;
                        self.solids.bodies.insert(id, single);
                        self.solids.cut_notes.push((id, revision, encode_cut(&c)));
                    }
                    _ => {
                        self.solids.bodies.insert(id, single);
                        self.changed.push(id);
                    }
                }
                if let Some(tree_id) = stem_tree {
                    self.solids.stems.insert(id, tree_id);
                }
                if let Some((mut pivot, across)) = hinge {
                    pivot -= shift;
                    self.trees.hinged_pivots.insert(id, (pivot, across));
                    self.trees.hinged.insert(id);
                    // The world hinge point rides the recentring: patch its local anchor.
                    if let Some(k) = (self.world.joints().iter())
                        .position(|j| j.a.0 == idx && j.b.is_none())
                    {
                        self.world.joint_mut(k).at_a -= shift;
                    }
                }
                for mut bond in bonds {
                    if bond.stem == id {
                        bond.stem_local -= shift;
                    }
                    if bond.branch == id {
                        bond.branch_local -= shift;
                    }
                    self.rejoin_bond(&bond);
                    if bond.branch == id && bond.foliage_kg > 0.0 {
                        // The branch body carries its foliage again (solver mass only;
                        // the solid's own mass stays its wood).
                        let body = &mut self.world.bodies[idx];
                        body.solver
                            .set_mass(&mut body.structure, 0, wood_mass + bond.foliage_kg);
                    }
                    self.solids.bonds.push(bond);
                }
                self.solids
                    .bonds
                    .sort_by(|a, b| (a.stem, a.branch).cmp(&(b.stem, b.branch)));
                self.world.wake_near(new_pos, 1.2);
                return 1;
            }
            self.remove_entity(id);
            return 0;
        }

        // Severed into >= 2 independent fragments!
        let holders: Vec<EntityId> = self
            .carrying
            .iter()
            .filter(|(_, c)| c.load == id)
            .map(|(&av, _)| av)
            .collect();
        for av in holders {
            self.let_go(av);
        }
        // Fragment facts in the old local frame, before any recentring.
        let frag_info: Vec<(Vec<DVec3>, f64)> = parts
            .iter()
            .map(|f| {
                (
                    f.cells().iter().map(|c| c.centroid).collect(),
                    f.mass(),
                )
            })
            .collect();
        let containing = |anchor: DVec3| -> usize {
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
        };
        self.remove_entity(id);
        // Aligned with `parts`: a fragment too light for a body is `None` (its mass is
        // dust-scale; bonds anchored in it lay their foliage and drop, below).
        let mut spawned: Vec<Option<(EntityId, DVec3, DVec3, DQuat)>> = Vec::new();
        for mut frag in parts {
            let shift = frag.recenter();
            let frag_pos = pos + turn * shift;
            let Some(mut body) =
                body_for_solid(&frag, frag_pos, turn, self.items.densities.as_ref())
            else {
                spawned.push(None);
                continue;
            };
            body.structure.velocity[0] = vel + spin.cross(frag_pos - pos);
            body.structure.angular_velocity[0] = spin;
            body.solver.reset_history(&body.structure);
            let new_id = self.add_unlifted(body);
            self.solids.bodies.insert(new_id, frag);
            spawned.push(Some((new_id, shift, frag_pos, turn)));
        }
        if let Some(tree_id) = stem_tree {
            for fid in spawned.iter().flatten() {
                self.solids.stems.insert(fid.0, tree_id);
            }
        }
        if let Some((pivot, across)) = hinge {
            let fi = containing(pivot);
            if let Some(Some((fid, shift, fpos, fturn))) = spawned.get(fi) {
                self.trees
                    .hinged_pivots
                    .insert(*fid, (pivot - shift, across));
                self.trees.hinged.insert(*fid);
                if let Some(fidx) = self.index(*fid) {
                    let joint = Joint::new(
                        &self.world,
                        ((fidx, 0), None),
                        (fpos + fturn * (pivot - shift), fturn * across, fturn * DVec3::Z),
                        JointKind::Hinge { range: None },
                    );
                    self.world.join(joint);
                }
            }
        }
        let total_wood: f64 = frag_info.iter().map(|(_, m)| *m).sum();
        for mut bond in bonds {
            let stem_entry = (bond.stem == id).then(|| {
                let fi = containing(bond.stem_local);
                (fi, spawned.get(fi).copied().flatten())
            });
            let branch_entry = (bond.branch == id).then(|| {
                let fi = containing(bond.branch_local);
                (fi, spawned.get(fi).copied().flatten())
            });
            let dropped = stem_entry.is_some_and(|(_, e)| e.is_none())
                || branch_entry.is_some_and(|(_, e)| e.is_none());
            if dropped {
                // A side anchored in a fragment too light for a body: lay the bond's
                // foliage at the surviving partner (same wood matter) and reset a
                // surviving branch body to its wood mass.
                let (mat, den, at) = {
                    let from = self
                        .solids
                        .bodies
                        .get(&bond.branch)
                        .or_else(|| self.solids.bodies.get(&bond.stem));
                    let at = [bond.branch, bond.stem]
                        .iter()
                        .find_map(|e| self.index(*e))
                        .map_or(pos, |i| self.world.bodies[i].structure.position[0]);
                    (
                        from.map_or_else(String::new, |s| s.material.clone()),
                        from.map_or(0.0, |s| s.density),
                        at,
                    )
                };
                self.lay_foliage(&mat, den, bond.foliage_kg, at);
                if bond.branch != id
                    && let (Some(bi), Some(sol)) = (
                        self.index(bond.branch),
                        self.solids.bodies.get(&bond.branch).cloned(),
                    )
                {
                    let body = &mut self.world.bodies[bi];
                    body.solver.set_mass(&mut body.structure, 0, sol.mass());
                }
                continue;
            }
            if let Some((_, Some((fid, shift, ..)))) = stem_entry {
                bond.stem = fid;
                bond.stem_local -= shift;
            }
            if let Some((fi, Some((fid, shift, ..)))) = branch_entry {
                let material = self
                    .solids
                    .bodies
                    .get(&fid)
                    .map_or_else(String::new, |s| s.material.clone());
                let density = self
                    .solids
                    .bodies
                    .get(&fid)
                    .map_or(0.0, |s| s.density);
                bond.branch = fid;
                bond.branch_local -= shift;
                // The outer pieces carry their share of the foliage away (by wood
                // mass); the stub keeps the rest on the bond.
                let mut laid_kg = 0.0;
                if total_wood > 0.0 {
                    for (oi, entry) in spawned.iter().enumerate() {
                        let Some((_, _, opos, _)) = entry else {
                            continue;
                        };
                        if oi == fi {
                            continue;
                        }
                        let share = bond.foliage_kg * frag_info[oi].1 / total_wood;
                        self.lay_foliage(&material, density, share, *opos);
                        laid_kg += share;
                    }
                }
                bond.foliage_kg -= laid_kg;
                if bond.foliage_kg > 0.0
                    && let Some(bi) = self.index(fid)
                {
                    let body = &mut self.world.bodies[bi];
                    body.solver.set_mass(
                        &mut body.structure,
                        0,
                        frag_info[fi].1 + bond.foliage_kg,
                    );
                }
            }
            self.rejoin_bond(&bond);
            self.solids.bonds.push(bond);
        }
        self.solids
            .bonds
            .sort_by(|a, b| (a.stem, a.branch).cmp(&(b.stem, b.branch)));
        self.world.wake_near(pos, 2.0);
        spawned.iter().filter(|e| e.is_some()).count()
    }
}
