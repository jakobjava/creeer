//! Shaft-chamber formation from crank matter (R-M7): a formed pump
//! whose grip is bridged by a rod body from a crank pin mounts a
//! shaft chamber (layout measured from poses) and binds its nozzle.

use super::heat_live::AMBIENT_PA;
use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::chamber::ChamberGeom;
use creeer_sim::items::{Form, Item};

impl ServerWorld {
    /// Every rod candidate body (solids + items) for shaft evidence.
    fn rod_bodies(&self) -> Vec<EntityId> {
        self.solids
            .bodies
            .keys()
            .copied()
            .chain(self.items.bodies.keys().copied())
            .collect()
    }

    /// A rod body's axis segment (centre, direction, half-length):
    /// solids by longest bounds axis, item rods along their prism.
    fn rod_segment(&self, e: EntityId) -> Option<(DVec3, DVec3, f64)> {
        if let Some(solid) = self.solids.bodies.get(&e) {
            let (pos, turn) = self.pose(e)?;
            let (blo, bhi) = solid.bounds()?;
            let ext = bhi - blo;
            let axis = if ext.x >= ext.y && ext.x >= ext.z {
                0
            } else if ext.y >= ext.z {
                1
            } else {
                2
            };
            let half = [ext.x, ext.y, ext.z][axis] * 0.5;
            if half < 0.05 {
                return None;
            }
            let dir = turn * [DVec3::X, DVec3::Y, DVec3::Z][axis];
            Some((pos + turn * solid.mass_properties().1, dir, half))
        } else if let Some(Item::Piece(p, _)) = self.items.bodies.get(&e) {
            let Form::Rod { length, .. } = p.form else {
                return None;
            };
            let (pos, turn) = self.pose(e)?;
            Some((pos, turn * DVec3::X, length * 0.5))
        } else {
            None
        }
    }

    /// Shaft formation from crank matter (R-M7): a formed pump
    /// chamber whose free-board grip is bridged by a rod body from
    /// a crank pin (axle + pin parts mounted by production
    /// commands) mounts a shaft chamber on that axle with the
    /// layout measured from the poses (crank plane basis = the
    /// axle's orthonormal frame; rod length pin-to-grip measured;
    /// closed angle from the assembly sweep) and binds its nozzle.
    /// Mounted once per (axle, free board); world-host axles only.
    pub(super) fn form_shaft_chambers(&mut self) {
        use creeer_sim::mech_world::{CrankBoardGeom, MechKind};
        // Candidate pumps: formed, unlinked, nozzle bound.
        let pumps: Vec<(usize, EntityId, EntityId, ChamberGeom, f64)> = self
            .chambers
            .iter()
            .enumerate()
            .filter(|(_, a)| a.formed && a.transfer_target.is_none())
            .filter_map(|(i, a)| {
                Some((
                    i,
                    a.free_board,
                    a.nozzle?,
                    a.chamber.geom.clone(),
                    a.chamber.geom.grip_lever_m,
                ))
            })
            .collect();
        if pumps.is_empty() {
            return;
        }
        // Axle + pin parts (owned snapshot; mount borrows mutably after).
        let pins: Vec<(u32, u32, f64, DVec3, DVec3, f64)> = self
            .mech
            .world
            .parts()
            .filter_map(|p| {
                let MechKind::CrankPin { offset } = p.kind else {
                    return None;
                };
                Some((p.id, p.axle?, offset, p.world_pos, p.world_axis, p.angle))
            })
            .collect();
        let mut cache: std::collections::HashMap<EntityId, Vec<EntityId>> =
            std::collections::HashMap::new();
        for (slot, free, nozzle_e, geom, grip_lever) in pumps {
            let (Some((fpos, fturn)), Some((xpos, xturn))) =
                (self.pose(free), self.pose(self.chambers[slot].fixed_board))
            else {
                continue;
            };
            let a = &self.chambers[slot];
            let hinge = xpos + xturn * a.hinge_in_fixed;
            let grip = fpos + fturn * (a.along * (grip_lever - geom.board_length_m / 2.0));
            let bias_n = self.assembly_bias(a);
            for &(pin_id, axle_id, crank_r, centre, axis_raw, theta_now) in &pins {
                if self.heat_live.shaft_bound.contains_key(&(axle_id, free)) {
                    continue;
                }
                let axis = axis_raw.normalize_or(DVec3::X);
                let u = axis.any_orthonormal_vector();
                let v = axis.cross(u);
                let (s, c) = creeer_math::det::sin_cos(theta_now);
                let pin_now = centre + (u * c + v * s) * crank_r;
                let rod_len = (pin_now - grip).length();
                if !(rod_len > 0.1 && rod_len < 3.0) {
                    continue;
                }
                // Rod evidence: a rod body touching the free board
                // whose axis segment passes within the data place
                // tolerance of the pin point (hand-laid precision).
                let rod_found = self.rod_bodies().iter().any(|&r| {
                    r != free
                        && self.touches(&mut cache, r, free)
                        && self.rod_segment(r).is_some_and(|(c, d, half)| {
                            let rel = pin_now - c;
                            let along = rel.dot(d).clamp(-half, half);
                            (pin_now - (c + d * along)).length()
                                <= self.heat_live.defaults.rod_place_tolerance_m
                        })
                });
                if !rod_found {
                    continue;
                }
                let hinge_m = [(hinge - centre).dot(u), (hinge - centre).dot(v)];
                let probe_geom = CrankBoardGeom {
                    crank_radius_m: crank_r,
                    rod_len_m: rod_len,
                    hinge_m,
                    closed_angle_rad: 0.0,
                };
                let mut min_a = f64::INFINITY;
                let mut assembled = true;
                for k in 0..360 {
                    #[allow(clippy::cast_precision_loss)]
                    let th = k as f64 * std::f64::consts::TAU / 360.0;
                    match probe_geom.board_angle(th, grip_lever) {
                        Some(angle) => min_a = min_a.min(angle),
                        None => {
                            assembled = false;
                            break;
                        }
                    }
                }
                if !assembled {
                    continue;
                }
                let crank = CrankBoardGeom {
                    closed_angle_rad: min_a,
                    ..probe_geom
                };
                if let Some(asm) = self.mech.world.mount_shaft_chamber(
                    axle_id,
                    geom.clone(),
                    crank,
                    bias_n,
                    0.0,
                    AMBIENT_PA,
                ) {
                    self.bind_shaft_nozzle(asm, nozzle_e);
                    self.heat_live.shaft_bound.insert((axle_id, free), asm);
                    let _ = pin_id;
                }
            }
        }
    }
}
