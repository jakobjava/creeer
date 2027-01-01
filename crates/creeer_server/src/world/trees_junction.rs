//! One compound's severance pass, split from `trees_sever.rs` for the
//! 400-line rule.

use super::*;

impl ServerWorld {
    /// One compound's severance pass (see `sever_overloaded_bonds`): every
    /// number comes from the compound cache (refreshed only when a piece's
    /// revision moved), so a tick is arithmetic over cached masses, centres
    /// and AABBs - contacts attribute across ALL pieces (including the root)
    /// by tight AABB + exact nearest-cell violation, so trunk contacts never
    /// bleed onto neighbouring branch bonds.
    pub(super) fn sever_compound_bonds(&mut self, root: EntityId, over_limit: u32) {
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
        let anchored_root = s.is_anchored();
        let applied_root: DVec3 = s.load.iter().copied().sum();
        let total_root = s.total_mass();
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
        // (What bears on the ground is shared among all the pieces near it; what another body
        // gives, a trunk, a log, is borne by the piece that touches it and by no other.)
        let mut on_bodies: Vec<(EntityId, DVec3, DVec3)> = Vec::new();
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
            match sup.other {
                Some(_) => on_bodies.push((pid, sup.point, sup.normal * sup.force)),
                None => bonded_supports.push((pid, sup.point, sup.normal, sup.force)),
            }
        }
        let (mut contact_loads, elastic_contacts, _) =
            self.distribute_elastic_supports(root, root_origin, turn, &cache, &bonded_supports);
        for (pid, point, force) in on_bodies {
            let Some(piece) = cache.pieces.iter().find(|p| p.0 == pid) else {
                continue;
            };
            let load = contact_loads.entry(pid).or_default();
            load.0 += force;
            load.1 += (point - (root_origin + turn * piece.3)).cross(force);
        }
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
            let mut f_inertial = (a_point - gravity) * m_branch;
            // A rooted compound held by its support carries an applied load
            // through its fibres even though the support's reaction cancels
            // the acceleration: the load's mass share rides the junction
            // exactly as the loose twin's acceleration share does.
            if anchored_root && total_root > 0.0 {
                f_inertial += applied_root * (m_branch / total_root);
            }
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
            // Pressed along itself a thin piece bows, and past Euler's load it folds.
            let bowed = match contact_loads.contains_key(&bond.branch) {
                true => self.bowed(&bond, piece, turn.conjugate() * f_contact),
                false => 1.0,
            };
            let stress = force.length() / area + moment.length() * bowed / section;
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
