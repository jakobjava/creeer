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
                }
            },
        )
        .collect()
}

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
    /// Up to `n` of the cells waiting, made (the first touch of new ground generates its
    /// terrain: about 200 cells at once, when eight players' surroundings came into reach
    /// together, took 9 ms).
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

    /// The trunks laid with every cell they need made now (a test's world, set up).
    #[cfg(test)]
    pub(super) fn lay_trunks_now(&mut self) {
        self.lay_trunks();
        self.make_cells(usize::MAX);
        self.lay_trunks();
    }

    /// Takes body `id` out of the world (a tree's part replaced by its pieces).
    pub(super) fn remove_entity(&mut self, id: EntityId) -> Option<Body> {
        let i = self.index(id)?;
        let body = self.world.bodies[i].clone();
        let map = self.world.retain_bodies(|k, _| k != i);
        self.surroundings.retain(&map);
        (self.ids, self.players) = (kept(&map, &self.ids), kept(&map, &self.players));
        self.reindex();
        self.ages.by_entity.remove(&id);
        self.trees.hinged.remove(&id);
        self.trees.hinged_pivots.remove(&id);
        self.solids.bodies.remove(&id);
        self.solids.stems.remove(&id);
        self.solids.foliage.remove(&id);
        self.solids.bonds.retain(|b| b.stem != id && b.branch != id);
        self.world.wake_near(body.structure.position[0], 1.0);
        Some(body)
    }
}
