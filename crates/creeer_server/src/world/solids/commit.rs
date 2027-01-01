//! Committing solid edits (split from `solids.rs` for the 400-line rule): the one
//! commit every caller shares — body rebuild, fragment spawn, and (for a bonded
//! crown) the compound remap in `commit_compound.rs`. A piece with no bonds
//! takes the single path here exactly as before compounds existed; a bonded
//! piece takes the compound path, which re-stands its whole body.

use super::*;

impl ServerWorld {
    /// Lays `kg` of foliage (as loose `Bulk` of the branch's wood matter) at `at`: what a
    /// severed branch piece carries away with it, mass conserved from its node bond.
    pub(in crate::world) fn lay_foliage(
        &mut self,
        material: &str,
        density: f64,
        kg: f64,
        at: DVec3,
    ) {
        if kg <= 1e-12 || kg.is_nan() {
            return;
        }
        self.lay_wood_chips(material, density, kg, at);
    }

    /// Commits a mutated `SolidBody` in place or severed; applied `cut` told as one message (rule e).
    /// `id` is the piece's solid id: a bonded crown's branch piece commits through
    /// the compound path (its whole body is re-stood), everything else here.
    pub(in crate::world) fn commit_solid(
        &mut self,
        id: EntityId,
        solid: SolidBody,
        cut: Option<SolidCut>,
    ) -> usize {
        self.commit_solid_with_shift(id, solid, cut).0
    }

    /// Like [`Self::commit_solid`], also returning the local recentering shift
    /// (`DVec3::ZERO` when severed, compound, or unshifted) so active drag
    /// sessions keep their seated kerf plane aligned to the recentered solid.
    pub(in crate::world) fn commit_solid_with_shift(
        &mut self,
        id: EntityId,
        solid: SolidBody,
        cut: Option<SolidCut>,
    ) -> (usize, DVec3) {
        self.mark_compound_dirty(id);
        if self.solids.piece_pose.contains_key(&id) || self.is_compound(id) {
            return (self.commit_solid_compound(id, solid), DVec3::ZERO);
        }
        self.commit_solid_single(id, solid, cut)
    }

    /// The single-solid commit (no bonds): body rebuilt in place, or the solid
    /// parts into independent fragment entities, stem tag / foliage seed /
    /// hinge following their fragments as they always have.
    fn commit_solid_single(
        &mut self,
        id: EntityId,
        solid: SolidBody,
        cut: Option<SolidCut>,
    ) -> (usize, DVec3) {
        let Some(idx) = self.index(id) else {
            return (0, DVec3::ZERO);
        };
        let was_solid = self.solids.bodies.contains_key(&id);
        // (A stump's wood has its tree's own frame, its origin at the foot, till it is cut.)
        let rooted = (self.is_rooted_root(id)).then(|| self.root_world_pose(id));
        // Commit makes a staged promotion real: apply its alignment about
        // the body origin, drop superseded registry entries (C6).
        let align = self
            .solids
            .pending
            .remove(&id)
            .map_or(DQuat::IDENTITY, |(_, align)| align);
        self.finish_promotion(id);
        let s = &self.world.bodies[idx].structure;
        let origin = (rooted.flatten()).map_or(s.position[0], |(origin, _)| origin);
        let (pos, turn) = (origin, (s.orientation[0] * align).normalize());
        let (vel, spin) = (s.velocity[0], s.angular_velocity[0]);

        // Stem tag and hinge pivot involving `id`, taken out now (removal below
        // would drop them) and reinserted remapped to the new frame(s).
        let stem_tree = self.solids.stems.remove(&id);
        // (Which tree stands on it: removing `id` below drops that too.)
        let stands = stem_tree.filter(|tree| self.trees.rooted.get(tree) == Some(&id));
        let hinge = self.trees.hinged_pivots.remove(&id);
        let hinge_strength = self.trees.hinged_strength.remove(&id);
        let rooted_anchor = self.trees.rooted_anchors.remove(&id);

        // Components read bonds (ADR-0059); without pack data the same
        // derivation runs topology-only (no invented strengths, LAWS 2).
        let law = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law_for_solid(&solid));
        let mut parts = solid.components_with_law(law.as_ref());
        if parts.is_empty() {
            self.remove_entity(id);
            return (0, DVec3::ZERO);
        }
        if parts.len() == 1 {
            let mut single = parts.pop().unwrap();
            let shift = single.recenter();
            let new_pos = pos + turn * shift;
            if let Some(mut body) =
                body_for_solid(&single, new_pos, turn, self.items.densities.as_ref())
            {
                body.structure.velocity[0] = vel + spin.cross(new_pos - pos);
                body.structure.angular_velocity[0] = spin;
                self.world.replace(idx, body);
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
                    // Strength carried over (measured at the sever; a blow
                    // on a falling stem does not re-measure the strip).
                    if let Some(s) = hinge_strength {
                        self.trees.hinged_strength.insert(id, s);
                    }
                    // The world hinge point rides the recentring: patch its local anchor.
                    if let Some(k) =
                        (self.world.joints().iter()).position(|j| j.a.0 == idx && j.b.is_none())
                    {
                        self.world.joint_mut(k).at_a -= shift;
                    }
                }
                if let Some(anchor) = rooted_anchor {
                    self.trees.rooted_anchors.insert(id, anchor - shift);
                    self.clamp_rooted_body(id);
                }
                self.world.wake_near(new_pos, 1.2);
                return (1, shift);
            }
            self.remove_entity(id);
            return (0, DVec3::ZERO);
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
        let beside = self.parted_beside(id);
        // Fragment facts in the old local frame, before any recentring.
        let frag_info: Vec<(Vec<DVec3>, f64)> = parts
            .iter()
            .map(|f| (f.cells().iter().map(|c| c.centroid).collect(), f.mass()))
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
        let foliage_seed = self.solids.foliage.remove(&id);
        self.remove_entity(id);
        // Aligned with `parts`: a fragment too light for a body is `None` (its mass is
        // dust-scale).
        let mut spawned: Vec<Option<(EntityId, DVec3, DVec3, DQuat)>> = Vec::new();
        for mut frag in parts {
            // Preserve the parent timber's paint seed across severance so cut
            // halves keep matching tone and grain instead of repainting on new ids.
            if frag.paint_seed == 0 {
                frag.paint_seed = id.0;
            }
            let shift = frag.recenter();
            let frag_pos = pos + turn * shift;
            let density = frag.density;
            let frag_mass = frag.mass();
            let Some(mut body) =
                body_for_solid(&frag, frag_pos, turn, self.items.densities.as_ref())
            else {
                // Too light for a body: lay its dust-scale mass where it was
                // rather than letting it vanish (LAWS 3).
                self.lay_chips_composition(
                    &self.composition_of(&frag),
                    density,
                    frag_mass,
                    frag_pos,
                );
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
        if let (Some(by), Some(Some(kept))) = (beside, spawned.get(containing(DVec3::ZERO)))
            && let Some(b) = self.index(kept.0)
        {
            // (Too much or too awkward for the one hand now, it falls.)
            let _ = self.take_beside(by, b);
        }
        if let Some(tree_id) = stem_tree {
            for fid in spawned.iter().flatten() {
                self.solids.stems.insert(fid.0, tree_id);
            }
        }
        if let Some(seed) = foliage_seed {
            for fid in spawned.iter().flatten() {
                self.solids.foliage.insert(fid.0, seed);
            }
        }
        if let Some((pivot, across)) = hinge {
            let fi = containing(pivot);
            if let Some(Some((fid, shift, fpos, fturn))) = spawned.get(fi) {
                self.trees
                    .hinged_pivots
                    .insert(*fid, (pivot - shift, across));
                self.trees.hinged.insert(*fid);
                if let Some(s) = hinge_strength {
                    self.trees.hinged_strength.insert(*fid, s);
                }
                if let Some(fidx) = self.index(*fid) {
                    let joint = Joint::new(
                        &self.world,
                        ((fidx, 0), None),
                        (
                            fpos + fturn * (pivot - shift),
                            fturn * across,
                            fturn * DVec3::Z,
                        ),
                        JointKind::Hinge { range: None },
                    );
                    self.world.join(joint);
                }
            }
        }
        if let Some(anchor) = rooted_anchor {
            let fi = containing(anchor);
            match spawned.get(fi) {
                Some(Some((fid, shift, _, _))) => {
                    self.trees.rooted_anchors.insert(*fid, anchor - shift);
                    if let Some(tree) = stands {
                        self.trees.rooted.insert(tree, *fid);
                    }
                    self.clamp_rooted_body(*fid);
                }
                _ => {
                    if let Some(tree) = stands {
                        self.trees.rooted.remove(&tree);
                    }
                }
            }
        }
        self.world.wake_near(pos, 2.0);
        (spawned.iter().filter(|e| e.is_some()).count(), DVec3::ZERO)
    }
}

#[cfg(test)]
#[path = "solid_persist_roundtrip_tests.rs"]
mod solid_persist_roundtrip_tests;
