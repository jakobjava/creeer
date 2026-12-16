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
    /// Expires severed stump/butt let-pass pairs (GS-9) from no-hinge
    /// falls: after 90 ticks the butt has fallen clear (or is balanced on
    /// the stump face, where renewed contact resolves the overlap gently),
    /// so the pair collides again. Hinged pairs collide at hinge tear in
    /// `release_hinges`; pairs whose bodies are gone are dropped.
    pub(super) fn release_separated_pairs(&mut self) {
        let pairs: Vec<((EntityId, EntityId), u64)> = self
            .trees
            .severed_pairs
            .iter()
            .map(|(k, v)| (*k, *v))
            .collect();
        for ((stem, stump), since) in pairs {
            let (Some(bi), Some(si)) = (self.index(stem), self.index(stump)) else {
                self.trees.severed_pairs.remove(&(stem, stump));
                continue;
            };
            if self.trees.hinged.contains(&stem) {
                continue;
            }
            if self.tick.saturating_sub(since) > 90 {
                self.world.let_collide(si, bi);
                self.trees.severed_pairs.remove(&(stem, stump));
            }
        }
    }

    /// Node bonds overloaded by the load they actually carry: a bonded branch's
    /// inertia and the contacts on its own hulls, against gravity, moment
    /// about its base. The free body of the branch piece,
    /// `m·a = m·g + F_bond + F_contacts`, gives the bond force as
    /// `m·(a − g) − F_contacts` with `a` the rigid-body acceleration at the
    /// branch's centre (the body's velocity/spin change over the tick,
    /// angular terms included) and `F_contacts` the normal forces the world
    /// reports on the compound attributed to this piece's cells. Junction
    /// stress `σ = |F|/A + |M|/W` at the base section must hold above the
    /// break stress for half a second of ticks: sustained overload tears
    /// fibres; a landing spike (energy going into flex the rigid model
    /// lacks) does not — measured: instant severance stripped 97% of bonds on
    /// landing (ADR-0046 addendum). Severance splits the compound: the branch
    /// becomes its own solid, its foliage is laid where it hangs, and both
    /// bodies keep the rigid motion (mass and momentum conserved).
    pub(super) fn sever_overloaded_bonds(&mut self) {
        // Half a second of sustained overload tears fibres; a single-tick rigid
        // landing impact resets once load settles below strength.
        const OVER_TICKS: u32 = 30;
        let roots: Vec<EntityId> = {
            // Rooted compounds are clamped: their branch bonds are not priced
            // by this tick (GS-10's structural tick owns rooted pricing; a
            // clamped stem's bonds were measured costing ~1.4 ms/tick for a
            // 42-tree stand whenever contacts woke the trees, GS-9 probe).
            let mut roots: Vec<EntityId> = self
                .solids
                .bonds
                .iter()
                .map(|b| b.stem)
                .filter(|root| !self.is_rooted_root(*root))
                .collect();
            roots.dedup();
            roots
        };
        for root in roots {
            self.sever_compound_bonds(root, OVER_TICKS);
        }
        // (roots are the bonds' stems, in sorted order)
    }

    /// One compound's severance pass (see `sever_overloaded_bonds`): every
    /// number comes from the compound cache (refreshed only when a piece's
    /// revision moved), so a tick is arithmetic over cached masses, centres
    /// and AABBs - contacts attribute across ALL pieces (including the root)
    /// by tight AABB + exact nearest-cell violation, so trunk contacts never
    /// bleed onto neighbouring branch bonds.
    fn sever_compound_bonds(&mut self, root: EntityId, over_limit: u32) {
        let Some(idx) = self.index(root) else {
            self.solids.prev_motion.remove(&root);
            return;
        };
        let s = &self.world.bodies[idx].structure;
        let (pos, turn, vel, spin) = (
            s.position[0],
            s.orientation[0],
            s.velocity[0],
            s.angular_velocity[0],
        );
        if self.world.bodies[idx].sleep.asleep {
            self.solids.prev_motion.insert(root, (vel, spin));
            return;
        }
        if !self.compound_cache_fresh(root) {
            self.refresh_compound_cache(root);
        }
        let Some(cache) = self.solids.compound_cache.get(&root).cloned() else {
            return;
        };
        let (prev_vel, prev_spin) = self
            .solids
            .prev_motion
            .get(&root)
            .copied()
            .unwrap_or((vel, spin));
        self.solids.prev_motion.insert(root, (vel, spin));
        let accel = (vel - prev_vel) / DT;
        let alpha = (spin - prev_spin) / DT;
        let gravity = self
            .world
            .planet
            .as_ref()
            .map_or(DVec3::ZERO, |p| p.acceleration(pos));
        let root_origin = pos - turn * cache.centre_root;
        // Contact forces on the compound this tick (normal component; the
        // world's `supports` is the last step's truth), attributed per piece:
        // branches before the stem (at a whorl the branch tube overlaps the
        // stem), by AABB in the root frame, exact cells only on a tie.
        let mut bonded_supports: Vec<(EntityId, DVec3, DVec3, f64)> = Vec::new();
        for sup in self.world.supports(idx) {
            let in_root = turn.conjugate() * (sup.point - pos) + cache.centre_root;
            // Tight AABB slack (10 cm covers the 2-hull sagitta without grabbing
            // unrelated neighbours 0.5 m away). Include piece 0 (the root) so a
            // contact directly on the stem attributes to the stem, never falsely
            // overloading an adjacent branch bond.
            const AABB_PAD: f64 = 0.10;
            let inside = |piece: &(EntityId, u32, f64, DVec3, DVec3, DVec3)| {
                (in_root.x > piece.4.x - AABB_PAD && in_root.x < piece.5.x + AABB_PAD)
                    && (in_root.y > piece.4.y - AABB_PAD && in_root.y < piece.5.y + AABB_PAD)
                    && (in_root.z > piece.4.z - AABB_PAD && in_root.z < piece.5.z + AABB_PAD)
            };
            let mut candidates: Vec<EntityId> = cache
                .pieces
                .iter()
                .filter(|p| inside(p))
                .map(|p| p.0)
                .collect();
            if candidates.len() > 1 {
                // Tie: the piece whose cells come nearest the point (root or branch).
                let violation = |pid: EntityId| -> f64 {
                    let Some(solid) = self.solids.bodies.get(&pid) else {
                        return f64::INFINITY;
                    };
                    let local = if pid == root {
                        in_root
                    } else if let Some(rel) = self.solids.piece_pose.get(&pid) {
                        rel.2.conjugate() * (in_root - rel.1)
                    } else {
                        return f64::INFINITY;
                    };
                    solid
                        .cells()
                        .iter()
                        .map(|cell| {
                            cell.faces
                                .iter()
                                .map(|f| f.normal.dot(local) - f.offset)
                                .fold(f64::NEG_INFINITY, f64::max)
                        })
                        .fold(f64::INFINITY, f64::min)
                };
                let mut best: Option<(f64, EntityId)> = None;
                for pid in &candidates {
                    let v = violation(*pid);
                    if best.is_none_or(|(bv, _)| v < bv) {
                        best = Some((v, *pid));
                    }
                }
                if let Some((_, pid)) = best {
                    candidates = vec![pid];
                }
            }
            let Some(pid) = candidates.into_iter().next() else {
                continue;
            };
            if pid == root {
                continue;
            }
            bonded_supports.push((pid, sup.point, sup.normal, sup.force));
        }
        let (contact_loads, elastic_contacts, _) =
            self.distribute_elastic_supports(root, root_origin, turn, &cache, &bonded_supports);
        let mut severed: Vec<(super::solids::NodeBond, DVec3)> = Vec::new();
        let bond_indices: Vec<usize> = self
            .solids
            .bonds
            .iter()
            .enumerate()
            .filter(|(_, b)| b.stem == root)
            .map(|(i, _)| i)
            .collect();
        for bi in bond_indices {
            let bond = self.solids.bonds[bi].clone();
            if !bond.break_stress.is_finite() || bond.base_radius <= 0.0 {
                continue;
            }
            let Some(piece) = cache
                .pieces
                .iter()
                .find(|(id, _, _, _, _, _)| *id == bond.branch)
            else {
                continue;
            };
            let m_branch = piece.2;
            let com = root_origin + turn * piece.3;
            let r = com - pos;
            let a_point = accel + alpha.cross(r) + spin.cross(spin.cross(r));
            let f_inertial = (a_point - gravity) * m_branch;
            let base = root_origin + turn * bond.stem_local;
            let (f_contact, m_about_centre) = contact_loads
                .get(&bond.branch)
                .copied()
                .unwrap_or((DVec3::ZERO, DVec3::ZERO));
            let force = f_inertial - f_contact;
            let m_contact = m_about_centre + (com - base).cross(f_contact);
            let moment = (com - base).cross(f_inertial) - m_contact;
            let r_base = bond.base_radius;
            let area = std::f64::consts::PI * r_base * r_base;
            let section = area * r_base / 4.0;
            let stress = force.length() / area + moment.length() / section;
            if stress > bond.break_stress {
                let over = bond.over_ticks.saturating_add(1);
                self.solids.bonds[bi].over_ticks = over;
                if over >= over_limit {
                    severed.push((bond, com));
                }
            } else {
                self.solids.bonds[bi].over_ticks = 0;
            }
        }
        if !elastic_contacts.is_empty() {
            let f_tot: f64 = bonded_supports
                .iter()
                .map(|(_, _, n, f)| *n * *f)
                .sum::<DVec3>()
                .length();
            self.apply_elastic_bed_friction(idx, &cache, &elastic_contacts, f_tot);
            let s = &self.world.bodies[idx].structure;
            self.solids
                .prev_motion
                .insert(root, (s.velocity[0], s.angular_velocity[0]));
        } else {
            self.world.bodies[idx].roll_lever = 0.0;
        }
        if severed.is_empty() {
            return;
        }
        // Split: lay each branch's foliage at its centre, spawn it free under
        // the compound's rigid motion, then re-stand the stem's compound.
        let Some(snap) = self.compound_snapshot(root) else {
            return;
        };
        for (bond, com) in &severed {
            let (material, density) = self
                .solids
                .bodies
                .get(&bond.branch)
                .map_or_else(|| (String::new(), 0.0), |s| (s.material.clone(), s.density));
            self.lay_foliage(&material, density, bond.foliage_kg, *com);
            self.solids.bonds.retain(|b| b.branch != bond.branch);
            if let Some(pose) = self.piece_world_pose(bond.branch) {
                self.spawn_severed_piece(bond.branch, pose, snap);
            }
        }
        self.rebuild_compound_body(root, snap);
    }
}

impl ServerWorld {
    /// Up to `n` of the cells waiting, made (the first touch of new ground generates its
    /// terrain: about 200 cells at once, when eight players' surroundings came into reach
    /// altogether, took 9 ms).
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

    /// Takes body `id` out of the world (a tree's part replaced by its pieces).
    /// When `id` is a compound root its pieces' solids, poses and foliage go
    /// with it (their bonds drop with it); a non-root piece has no body and
    /// this returns `None`.
    pub(super) fn remove_entity(&mut self, id: EntityId) -> Option<Body> {
        let i = self.index(id)?;
        let body = self.world.bodies[i].clone();
        let pieces: Vec<EntityId> = super::solids::compound_pieces(&self.solids, id)
            .iter()
            .map(|(pid, _, _)| *pid)
            .collect();
        let map = self.world.retain_bodies(|k, _| k != i);
        self.surroundings.retain(&map);
        (self.ids, self.players) = (kept(&map, &self.ids), kept(&map, &self.players));
        self.reindex();
        self.ages.by_entity.remove(&id);
        self.trees.hinged.remove(&id);
        self.trees.hinged_pivots.remove(&id);
        self.trees.hinged_strength.remove(&id);
        self.trees.rooted_anchors.remove(&id);
        self.trees.rooted.retain(|_, root| *root != id);
        let dead_cuts: Vec<u64> = self
            .trees
            .rooted_cut
            .keys()
            .filter(|tree| !self.trees.rooted.contains_key(tree))
            .copied()
            .collect();
        for tree in dead_cuts {
            self.trees.rooted_cut.remove(&tree);
        }
        let dead_pending: Vec<u64> = self
            .trees
            .rooted_pending
            .keys()
            .filter(|tree| !self.trees.rooted.contains_key(tree))
            .copied()
            .collect();
        for tree in dead_pending {
            self.trees.rooted_pending.remove(&tree);
        }
        for pid in pieces {
            self.solids.piece_pose.remove(&pid);
            self.solids.piece_hulls.remove(&pid);
            self.solids.bodies.remove(&pid);
            self.solids.stems.remove(&pid);
            self.solids.foliage.remove(&pid);
        }
        self.solids.prev_motion.remove(&id);
        self.solids.bonds.retain(|b| b.stem != id && b.branch != id);
        self.world.wake_near(body.structure.position[0], 1.0);
        Some(body)
    }
}
