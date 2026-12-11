//! Trees saved and restored (split from `trees.rs` for the 400-line rule): what a save
//! keeps of the trees (cuts, felled heights, hinged stems, node bonds), its restore, the
//! migration of pre-v24 felled parts to born solids, and node-bond severance by load.

use super::*;
use creeer_sim::scatter::Cell;
use creeer_sim::trees::Part;

impl ServerWorld {
    /// Node bonds whose junction stress (σ = |F|/A + |M|/W at the branch base, F the
    /// joint point force and M its limit torques) has held above their break stress
    /// for half a second of ticks: the bond severs (exactly once, by removing it here),
    /// its foliage is laid where the branch now hangs, and the branch goes on with its
    /// wood mass alone. Sustained overload tears fibres; a crown's landing spike
    /// (a few ticks, energy going into flex the rigid model lacks) does not — measured:
    /// instant severance stripped 97% of bonds on landing (ADR-0046 addendum).
    pub(super) fn sever_overloaded_bonds(&mut self) {
        const OVER_TICKS: u32 = 30;
        let mut i = 0;
        while i < self.solids.bonds.len() {
            let bond = self.solids.bonds[i].clone();
            if !bond.break_stress.is_finite() || bond.base_radius <= 0.0 {
                i += 1;
                continue;
            }
            let (Some(si), Some(bi)) = (self.index(bond.stem), self.index(bond.branch)) else {
                i += 1;
                continue;
            };
            let (force, moment) = (self.world.joints().iter())
                .find(|j| {
                    (j.a.0 == si && j.b == Some((bi, 0))) || (j.a.0 == bi && j.b == Some((si, 0)))
                })
                .map_or((0.0, 0.0), |j| {
                    let m = (0..3).map(|k| j.stop_torque(k)).sum::<f64>().abs();
                    (j.force().length(), m)
                });
            let r = bond.base_radius;
            let stress = force / (std::f64::consts::PI * r * r)
                + moment / (std::f64::consts::PI * r * r * r / 4.0);
            let over = if stress > bond.break_stress {
                bond.over_ticks + 1
            } else {
                0
            };
            self.solids.bonds[i].over_ticks = over;
            if over < OVER_TICKS {
                i += 1;
                continue;
            }
            while let Some(k) = (self.world.joints().iter()).position(|j| {
                (j.a.0 == si && j.b == Some((bi, 0))) || (j.a.0 == bi && j.b == Some((si, 0)))
            }) {
                self.world.remove_joint(k);
            }
            self.solids.bonds.remove(i);
            // The severed branch collides with its former siblings again.
            for sib in self
                .solids
                .bonds
                .iter()
                .filter(|b| b.stem == bond.stem)
                .map(|b| b.branch)
                .collect::<Vec<_>>()
            {
                if let Some(si) = self.index(sib) {
                    self.world.let_collide(bi, si);
                }
            }
            let (material, density, at, wood) = {
                let sol = self.solids.bodies.get(&bond.branch);
                (
                    sol.map_or_else(String::new, |s| s.material.clone()),
                    sol.map_or(0.0, |s| s.density),
                    self.world.bodies[bi].structure.position[0],
                    sol.map_or(0.0, |s| s.mass()),
                )
            };
            self.lay_foliage(&material, density, bond.foliage_kg, at);
            if wood > 0.0 {
                let body = &mut self.world.bodies[bi];
                body.solver.set_mass(&mut body.structure, 0, wood);
            }
            self.world.wake_near(at, 1.0);
        }
    }
}

impl ServerWorld {
    /// What was done to the trees, as a save keeps it. The legacy part/counter fields are
    /// written empty (byte-compatible; W3-8 deletes them): a felled tree now saves as its
    /// born solids (`SOLI`), its node bonds (below), and its stump solid.
    pub(super) fn saved_trees(&self) -> creeer_sim::save::SavedTrees {
        let t = &self.trees;
        let mut bonds: Vec<(u32, u32, f64, DVec3, DVec3, f64, f64)> = self
            .solids
            .bonds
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
        bonds.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        creeer_sim::save::SavedTrees {
            cuts: t.cuts.iter().map(|(id, c)| (*id, c.clone())).collect(),
            felled: t.felled.iter().map(|(id, z)| (*id, *z)).collect(),
            parts: Vec::new(),
            hinged: t.hinged.iter().map(|id| id.0).collect(),
            trunks: t.trunks as u64,
            bucks: Vec::new(),
            limbing: Vec::new(),
            cells: t.cells.keys().map(|c| c.key()).collect(),
            pending: t.pending.iter().map(|c| c.key()).collect(),
            edits: t.edits as u64,
            bonds,
        }
    }

    /// What a save kept of the trees. Legacy `parts` are not restored here: `persist`
    /// migrates them to born solids after the saved solids are back (one migration place).
    pub(super) fn restore_trees(&mut self, saved: creeer_sim::save::SavedTrees) {
        let t = &mut self.trees;
        t.cuts = saved.cuts.into_iter().collect();
        t.felled = saved.felled.into_iter().collect();
        t.hinged = saved.hinged.into_iter().map(EntityId).collect();
        #[allow(clippy::cast_possible_truncation)] // as many as were laid
        let trunks = saved.trunks as usize;
        t.trunks = trunks.min(self.world.statics.len());
        self.solids.bonds = saved
            .bonds
            .into_iter()
            .map(
                |(
                    stem,
                    branch,
                    foliage_kg,
                    stem_local,
                    branch_local,
                    break_stress,
                    base_radius,
                )| {
                    super::solids::NodeBond {
                        stem: EntityId(stem),
                        branch: EntityId(branch),
                        foliage_kg,
                        stem_local,
                        branch_local,
                        break_stress,
                        over_ticks: 0,
                        base_radius,
                    }
                },
            )
            .collect();
        t.log = t.cuts.keys().chain(t.felled.keys()).copied().collect();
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

    /// Migrates pre-v24 felled parts to born solids at their saved poses (the one
    /// migration place for them): the stem span and its kept branches are spawned as
    /// solids bonded at their nodes, replacing each legacy part body. A part still on
    /// its hinge gets a hinge at its span's centreline point (the saved pivot was the
    /// old hull's, not stored — documented approximation, ADR-0046 addendum). The tree
    /// a part fell from is matched by its cut height, first unclaimed such tree.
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
            let Some(body) = super::solids::body_for_solid(
                &stem,
                origin + turn * shift,
                turn,
                self.items.densities.as_ref(),
            ) else {
                continue;
            };
            let stem_id = self.add_unlifted(body);
            self.solids.bodies.insert(stem_id, stem);
            if let Some((tree_id, _)) = self
                .trees
                .felled
                .iter()
                .find(|(tid, z)| {
                    (*z - part.from).abs() < 1e-9 && !self.solids.stems.values().any(|v| v == *tid)
                })
                .map(|(tid, z)| (*tid, *z))
            {
                self.solids.stems.insert(stem_id, tree_id);
            }
            self.spawn_branches(&grown, species, stem_id, shift, origin, turn, part.from);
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
            }
        }
        self.lay_trunks();
    }
}
