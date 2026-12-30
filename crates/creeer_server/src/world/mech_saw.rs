//! Powered contacts (W3-6, ADR-0049 addendum; GS-5 routing; GS-13 heads
//! from spec data): the saw blade and the trip hammer are pure motion
//! sources in the sim (`MechKind::Saw`/`Cam` report blade power and hammer
//! drop energy); here the server turns each into a locked head and a
//! presentation (the disc's feed ray, the anvil-past ray, the dust heap at
//! the blade) and hands it to the one strike handler (`contact_work.rs`),
//! which sizes, lays, commits and hooks it exactly as a hand blow -- a saw
//! on a built structure therefore works its part solid like any blow, and
//! a crowned stem like any other member. No raw plane cut, no invented
//! hardness or mass, and no head material constant (LAWS 2): each head's
//! law -- hardness, density -- resolves from the material id its spec
//! carries (GS-13), and the blade's tooth pitch rides the same spec into
//! the one sizing.

use super::contact_work::{WorkLay, WorkRay};
use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, ContactProfile, Item};
use creeer_sim::mech_world::{CamStrike, MechKind, MechPart, MountHost, SawHit};

impl ServerWorld {
    /// World velocity of a mech part's centre: its host body's point
    /// velocity at the part's mount node (mech #4: the joint the part is
    /// bolted to, clamped to the body's last joint), or rest for a
    /// world-mounted part.
    fn part_centre_velocity(&self, part: &MechPart) -> DVec3 {
        match part.host {
            MountHost::World => DVec3::ZERO,
            MountHost::Entity(e, node) => self.index(EntityId(e)).map_or(DVec3::ZERO, |i| {
                let s = &self.world.bodies[i].structure;
                let n = (node as usize).min(s.position.len() - 1);
                s.velocity[n] + s.angular_velocity[n].cross(part.world_pos - s.position[n])
            }),
        }
    }

    /// A powered blade (`MechKind::Saw`) on any workable solid (ADR-0126): the work its drag
    /// took from the shaft is saved up on the contact until it pays for a bite of kerf
    /// (`mech_blade.rs`), which goes through the one handler as a toothed contact of that
    /// work. Matter that does not press on the blade takes no work from it and loses nothing,
    /// however long it spins. Dust is the removed volume at the solid's density, in the one
    /// heap at the blade. Every matter the handler resolves is worked the same (GS-13).
    pub(super) fn apply_saw_hits(&mut self, hits: &[SawHit]) {
        for hit in hits {
            let id = EntityId(hit.entity);
            let (Some(part), Some(blade)) = (
                self.mech.world.part(hit.saw_id).cloned(),
                self.blade(hit.saw_id),
            ) else {
                continue;
            };
            // The head law is the spec's own pack row (GS-13): no row, no
            // contact -- a blade of unknown matter cannot be presented.
            let Some(head_law) = self.workpiece_law(&blade.head) else {
                continue;
            };
            let Some(idx) = self.index(id) else {
                continue;
            };
            if !self.solids.bodies.contains_key(&id) {
                let _ = self.ensure_solid(id);
            }
            let (centre_w, blade_r) = (blade.disc.centre, blade.disc.radius);
            let mat_vel = {
                let s = &self.world.bodies[idx].structure;
                s.velocity[0] + s.angular_velocity[0].cross(centre_w - s.position[0])
            };
            let feed = self.part_centre_velocity(&part) - mat_vel;
            let share = self.rim_share(blade.id, id);
            let press = self.mech.blades.press.entry((blade.id, id)).or_default();
            press.saved += hit.power_w * DT * share;
            let saved = press.saved;
            let Some(bite) = self.plan_bite(&blade, id, saved, feed) else {
                continue;
            };
            let edge_w = blade.disc.axis.cross(bite.kerf.into);
            // Impulse of the contact (N·s): the resisting torque the power
            // implies over the bite, at the rim: `E/(|ω|·R)`. The
            // sizing reads energy today; the impulse rides along as the
            // stroke's carried momentum.
            let impulse = if part.speed.abs() > 1e-9 && blade_r > 0.0 {
                bite.work / (part.speed.abs() * blade_r)
            } else {
                0.0
            };
            let locked = LockedHead {
                entity: None,
                profile: ContactProfile::Toothed {
                    kerf: blade.kerf,
                    pitch: blade.pitch,
                    length: 2.0 * blade_r,
                    tip_radius: 0.0,
                },
                hardness_pa: head_law.hardness,
                material: blade.head.clone(),
                edge_axis_piece: DVec3::ZERO,
                mark_style: None,
            };
            let done = self.work_entity_ray(
                None,
                id,
                centre_w,
                bite.aim,
                bite.work,
                impulse,
                &locked,
                WorkRay::Disc {
                    centre: centre_w,
                    radius: blade_r,
                    bite: bite.kerf,
                },
                Some(edge_w),
                WorkLay::HeapAt(centre_w),
            );
            // The bite used up its work: what the matter gave less of (a corner) is kept for the
            // next, and what it refused went to heat.
            let removed = done.map_or(0.0, |d| d.removed_m3);
            let whole = bite.kerf.depth * bite.volume_per_depth;
            if let Some(press) = self.mech.blades.press.get_mut(&(blade.id, id)) {
                let used = if removed > 0.0 {
                    bite.work * (removed / whole)
                } else {
                    bite.work
                };
                press.saved -= used;
            }
            if let Some(done) = done.filter(|d| d.pieces >= 2) {
                for av in self.avatars() {
                    if let Some(i) = self.index(av)
                        && (self.world.bodies[i].structure.position[0] - centre_w).length() < 8.0
                    {
                        self.note(av, format!("{} pieces lie apart", done.pieces));
                    }
                }
            }
        }
    }

    /// Trip-hammer strikes (`MechKind::Cam`) as blunt contacts: the drop's
    /// own energy (`m·g·h` from the sim) and impulse, the hammer head the
    /// cam part's own spec material (GS-13): its hardness gates the chip
    /// and its density sizes the head from the hammer's mass (radius
    /// `∛(3m/4πρ)` — the one stated geometric approximation, an equivalent
    /// sphere for a head no solid entity in the world measures yet;
    /// see the ADR-0071 GS-13 addendum and future-improvements). The ray
    /// reaches in from just behind the anvil point, as on the hand path.
    /// Brittle rock chips by the sizing's hardness gate and fracture
    /// energies; timber only bruises (the impulse in `mech_before`
    /// already moved it). Removed matter lies as grit.
    pub(super) fn apply_cam_strikes(&mut self, strikes: &[CamStrike]) {
        for strike in strikes {
            let Some(target) = strike.target else {
                continue;
            };
            let id = EntityId(target);
            let Some(part) = self.mech.world.part(strike.cam_id).cloned() else {
                continue;
            };
            let (hammer_mass, head_material) = match &part.kind {
                MechKind::Cam {
                    hammer_mass,
                    head_material,
                    ..
                } => (*hammer_mass, head_material.clone()),
                _ => continue,
            };
            let Some(head_law) = self.workpiece_law(&head_material) else {
                continue;
            };
            let j = strike.impulse.length();
            if j <= 0.0 || !j.is_finite() || hammer_mass <= 0.0 || !hammer_mass.is_finite() {
                continue;
            }
            let dir_w = strike.impulse / j;
            let tip_radius = creeer_math::det::cbrt(
                3.0 * hammer_mass / (4.0 * std::f64::consts::PI * head_law.density),
            );
            let locked = LockedHead {
                entity: None,
                profile: ContactProfile::Blunt { tip_radius },
                hardness_pa: head_law.hardness,
                material: head_material,
                edge_axis_piece: DVec3::ZERO,
                mark_style: None,
            };
            self.work_entity_ray(
                None,
                id,
                strike.at,
                dir_w,
                strike.energy,
                j,
                &locked,
                WorkRay::Past,
                Some(dir_w.any_orthonormal_vector()),
                WorkLay::Scatter,
            );
        }
    }

    /// `mass` kg of sawdust of `material` at the blade `at`: merged into the laid dust heap of
    /// the same matter already lying there (as digging merges into its heap), or laid as a new
    /// heap beside the blade. Sawing a log through therefore leaves one pile, not one entity
    /// per tick.
    pub(super) fn lay_sawdust(
        &mut self,
        composition: &[(String, f64)],
        density: f64,
        mass: f64,
        at: DVec3,
    ) {
        let dust = Bulk {
            mass,
            composition: composition.to_vec(),
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: 0.03,
            bulk_density: 0.35 * density,
            phase_fraction_solid: 1.0,
        };
        if let Some(id) = self.sawdust_under(composition, at)
            && let Some((Item::Bulk(lying), ..)) = self.items.laid.get_mut(&id)
        {
            lying.merge(&dust);
            self.items.laid_log.push(id);
            return;
        }
        let up = character::plumb(&self.world, at);
        self.lay(Item::Bulk(dust), at, DQuat::from_rotation_arc(DVec3::Z, up));
    }

    /// The heap of it that lies on the ground under the blade (`lay` puts it there), so near the
    /// ground point, not the blade height.
    fn sawdust_under(&self, composition: &[(String, f64)], at: DVec3) -> Option<u64> {
        let ground = self.ground_under(at);
        (self.items.laid.iter())
            .find(|(_, (item, centre, _))| {
                matches!(item, Item::Bulk(b) if b.composition == composition)
                    && (*centre - ground).length_squared() < 0.09
            })
            .map(|(&id, _)| id)
    }

    /// `mass` kg off the heap that `lay_sawdust` would add to, if that is less than all of it.
    pub(super) fn unlay_sawdust(
        &mut self,
        composition: &[(String, f64)],
        mass: f64,
        at: DVec3,
    ) -> bool {
        let Some(id) = self.sawdust_under(composition, at) else {
            return false;
        };
        let Some((Item::Bulk(lying), ..)) = self.items.laid.get_mut(&id) else {
            return false;
        };
        if mass >= lying.mass {
            return false;
        }
        lying.mass -= mass;
        self.items.laid_log.push(id);
        true
    }
}
