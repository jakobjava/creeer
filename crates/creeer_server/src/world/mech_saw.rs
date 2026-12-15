//! Powered contacts (W3-6, ADR-0049 addendum): the saw blade and the trip
//! hammer are pure motion sources in the sim (`MechKind::Saw`/`Cam` report
//! blade power and hammer drop energy); here the server turns each into a
//! [`Contact`] and runs the same `apply_contact` → chips → `commit_solid`
//! path a hand blow takes. No raw plane cut, no invented hardness or mass:
//! the head is hardened tool steel from pack data (`steel_hardened`, the
//! catalogue blade/hammer steel: law hardness 6.0 GPa, density 7850 kg/m³).

use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, ContactProfile, Item};
use creeer_sim::mech_world::{CamStrike, MechKind, MechPart, MountHost, SawHit};
use creeer_sim::solid::work::{Contact, apply_contact};
use creeer_sim::solid::{SolidBody, SolidCut};

/// Head material of saw teeth / hammer faces: hardened tool steel.
const HEAD_STEEL: &str = "steel_hardened";

/// Where a powered contact's removed matter goes: sawdust merged into the
/// one heap at the blade (ADR-0049), or grit scattered at the hit point.
pub(super) enum Dust {
    HeapAt(DVec3),
    Scatter,
}

/// How the contact's ray reaches the solid: along the feed through the disc
/// plane, or in from just behind the strike point (the hand path's 0.45 m,
/// falling back to 0.8 m).
pub(super) enum Ray {
    Disc {
        centre_w: DVec3,
        into_w: DVec3,
        radius: f64,
    },
    Past {
        at_w: DVec3,
        dir_w: DVec3,
    },
}

/// What one emitted contact did: pieces, removed volume, wear, cut.
pub(super) struct Emitted {
    pub count: usize,
    #[allow(dead_code)] // step 7's auger turns ledger per-tick removal here
    pub removed_m3: f64,
    pub wear_m3: f64,
    pub cut: SolidCut,
}

impl ServerWorld {
    /// One emitted contact on `id` (powered or hand, ADR-00XX): raycast
    /// per `ray`, `apply_contact` at `energy_j`/`impulse_n_s` with the
    /// `head_material` head, removed matter laid per `dust` past
    /// `dust_min_kg` (bark on a peel cut, GS-2), a changed cut commits.
    /// `None` when nothing was presented or the material refused.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_contact(
        &mut self,
        id: EntityId,
        ray: Ray,
        profile: ContactProfile,
        head_material: &str,
        edge_w: DVec3,
        energy_j: f64,
        impulse_n_s: f64,
        dust: Dust,
        dust_min_kg: f64,
    ) -> Option<Emitted> {
        // Take ownership of an existing solid instead of cloning it per
        // contact; a first promotion returns the clone `ensure_solid` keeps
        // staged. The staged frame alignment (`align`, audit C6/ADR-0052)
        // joins the body orientation for every world<->local transform and
        // is consumed by `commit_solid`. Unchanged/refused contacts put an
        // owned solid back and leave a staged promotion staged.
        let owned = self.solids.bodies.remove(&id);
        let was_owned = owned.is_some();
        let (mut solid, align) = match owned {
            Some(s) => (s, DQuat::IDENTITY),
            None => self.ensure_solid(id)?,
        };
        let restore = |w: &mut Self, solid: SolidBody| {
            if was_owned {
                w.solids.bodies.insert(id, solid);
            }
        };
        let pose = match self.index(id) {
            Some(idx) => {
                let s = &self.world.bodies[idx].structure;
                Some((s.position[0], (s.orientation[0] * align).normalize()))
            }
            None => self.piece_world_pose(id),
        };
        let Some((pos, turn)) = pose else {
            restore(self, solid);
            return None;
        };
        let (Some(work_law), Some(head_law)) = (
            self.workpiece_law(&solid.material),
            self.workpiece_law(head_material),
        ) else {
            restore(self, solid);
            return None;
        };
        let friction = self.tool_friction(head_material, &solid.material);
        let inv = turn.conjugate();
        let is_past = matches!(ray, Ray::Past { .. });
        let (origin, dir, max_t, disc) = match ray {
            Ray::Disc {
                centre_w,
                into_w,
                radius,
            } => {
                let centre_l = inv * (centre_w - pos);
                let into_l = (inv * into_w).normalize_or_zero();
                if into_l == DVec3::ZERO {
                    restore(self, solid);
                    return None;
                }
                let diag = solid.bounds().map_or(radius, |(lo, hi)| (hi - lo).length());
                let reach = radius + diag;
                (
                    centre_l - into_l * reach,
                    into_l,
                    2.0 * reach,
                    Some((centre_l, radius)),
                )
            }
            Ray::Past { at_w, dir_w } => {
                let at_l = inv * (at_w - pos);
                let dir_l = (inv * dir_w).normalize_or_zero();
                if dir_l == DVec3::ZERO {
                    restore(self, solid);
                    return None;
                }
                (at_l - dir_l * 0.45, dir_l, 1.5, None)
            }
        };
        let mut hit = solid.raycast(origin, dir, max_t);
        if hit.is_none() && is_past {
            hit = solid.raycast(origin - dir * 0.35, dir, 2.5);
        }
        let Some(hit) = hit else {
            restore(self, solid);
            return None;
        };
        if let Some((centre_l, radius)) = disc
            && (hit.point - centre_l).length() > radius + 1e-9
        {
            // The feed line meets the workpiece outside the disc: the
            // blade's rim never reaches it this tick.
            restore(self, solid);
            return None;
        }
        let contact = Contact {
            profile,
            hardness_pa: head_law.hardness,
            friction,
            aim_dir: dir,
            edge_dir: (inv * edge_w).normalize_or_zero(),
            energy_j,
            impulse_n_s,
        };
        let outcome = match apply_contact(&mut solid, &work_law, hit, &contact) {
            Ok(o) => o,
            Err(_) => {
                restore(self, solid);
                return None;
            }
        };
        if !outcome.changed {
            restore(self, solid);
            return None;
        }
        let (mat, density) = (solid.material.clone(), solid.density);
        let removed_mass = outcome.removed_m3 * density;
        if removed_mass > dust_min_kg
            && let SolidCut::Peel { radius, .. } = &outcome.cut
        {
            let hit_world = pos + turn * hit.point;
            self.lay_bark_strips(&mat, removed_mass, hit_world, *radius, Some(density));
        } else if removed_mass > dust_min_kg {
            match dust {
                Dust::HeapAt(at) => self.lay_sawdust(&mat, density, removed_mass, at),
                Dust::Scatter => {
                    let hit_world = pos + turn * hit.point;
                    self.lay_bulk(
                        &mat,
                        density,
                        removed_mass,
                        hit_world,
                        0.03,
                        0.35,
                        2700.0,
                        0.0,
                    );
                }
            }
        }
        // A chip split off after the cut is told as the whole shape (one
        // cut message follows one revision), as on the hand path.
        let (cut, removed_m3, wear_m3) = (outcome.cut.clone(), outcome.removed_m3, outcome.wear_m3);
        let told = outcome.chips.is_empty().then_some(outcome.cut);
        let count = self.commit_solid(id, solid, told);
        Some(Emitted {
            count,
            removed_m3,
            wear_m3,
            cut,
        })
    }

    /// One powered contact (the saw/cam wrapper over `emit_contact`):
    /// the hardened-steel head, dust laid only past 0.1 g a tick, as
    /// before the generalisation (ADR-00XX).
    #[allow(clippy::too_many_arguments)]
    fn powered_contact(
        &mut self,
        id: EntityId,
        ray: Ray,
        profile: ContactProfile,
        edge_w: DVec3,
        energy_j: f64,
        impulse_n_s: f64,
        dust: Dust,
    ) -> Option<usize> {
        self.emit_contact(
            id,
            ray,
            profile,
            HEAD_STEEL,
            edge_w,
            energy_j,
            impulse_n_s,
            dust,
            1e-4,
        )
        .map(|e| e.count)
    }

    /// World velocity of a part's centre (host point velocity, or rest).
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

    /// Powered circular sawblade (`MechKind::Saw`): each hit a toothed
    /// contact of `power_w·DT` J along the feed (blade-centre velocity
    /// less the material's, in the disc plane; edge `axis × into`).
    /// Feed slower than 0.1 mm/tick presents nothing. Kerf dust heaps at
    /// the blade. Crowned parts are refused (worked by hand first).
    pub(super) fn apply_saw_hits(&mut self, hits: &[SawHit]) {
        for hit in hits {
            let id = EntityId(hit.entity);
            let Some(part) = self.mech.world.part(hit.saw_id).cloned() else {
                continue;
            };
            let MechKind::Saw {
                radius: blade_r,
                kerf,
            } = part.kind
            else {
                continue;
            };
            if self.has_kept_branches(id) {
                continue;
            }
            let axis_w = part.world_axis.normalize_or(DVec3::X);
            let centre_w = part.world_pos;
            let Some(idx) = self.index(id) else {
                continue;
            };
            let mat_vel = {
                let s = &self.world.bodies[idx].structure;
                s.velocity[0] + s.angular_velocity[0].cross(centre_w - s.position[0])
            };
            let rel = self.part_centre_velocity(&part) - mat_vel;
            let feed_w = rel - axis_w * rel.dot(axis_w);
            let feed_len = feed_w.length();
            if feed_len * DT < 1e-4 || !feed_len.is_finite() {
                continue;
            }
            let into_w = feed_w / feed_len;
            let edge_w = axis_w.cross(into_w);
            // Impulse of the contact (N·s): the resisting torque the power
            // implies (`P/|ω|`) acting a tick at the rim, `τ·DT/R`. The
            // sizing reads energy today; the impulse rides along as the
            // stroke's carried momentum.
            let impulse = if part.speed.abs() > 1e-9 && blade_r > 0.0 {
                hit.power_w * DT / (part.speed.abs() * blade_r)
            } else {
                0.0
            };
            let count = self.powered_contact(
                id,
                Ray::Disc {
                    centre_w,
                    into_w,
                    radius: blade_r,
                },
                ContactProfile::Toothed {
                    kerf,
                    pitch: 0.0,
                    length: 2.0 * blade_r,
                    tip_radius: 0.0,
                },
                edge_w,
                hit.power_w * DT,
                impulse,
                Dust::HeapAt(centre_w),
            );
            if let Some(count) = count.filter(|&n| n >= 2) {
                for av in self.avatars() {
                    if let Some(i) = self.index(av)
                        && (self.world.bodies[i].structure.position[0] - centre_w).length() < 8.0
                    {
                        self.note(av, format!("{count} pieces lie apart"));
                    }
                }
            }
        }
    }

    /// Trip-hammer strikes (`MechKind::Cam`) as blunt contacts: the drop's
    /// own energy (`m·g·h` from the sim) and impulse, the hammer head a
    /// hardened-steel sphere of the hammer's mass at the steel law's
    /// density (radius `∛(3m/4πρ)` — the spherical-head assumption,
    /// recorded in the ADR addendum; no hammer-head row exists in the
    /// packs yet). The ray reaches in from just behind the anvil point,
    /// as on the hand path. Brittle rock chips by the sizing's hardness
    /// gate and fracture energies; timber only bruises (the impulse in
    /// `mech_before` already moved it). Removed matter lies as grit.
    pub(super) fn apply_cam_strikes(&mut self, strikes: &[CamStrike]) {
        let Some(head_law) = self.workpiece_law(HEAD_STEEL) else {
            return;
        };
        for strike in strikes {
            let Some(target) = strike.target else {
                continue;
            };
            let id = EntityId(target);
            let Some(part) = self.mech.world.part(strike.cam_id).cloned() else {
                continue;
            };
            let MechKind::Cam { hammer_mass, .. } = part.kind else {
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
            self.powered_contact(
                id,
                Ray::Past {
                    at_w: strike.at,
                    dir_w,
                },
                ContactProfile::Blunt { tip_radius },
                dir_w.any_orthonormal_vector(),
                strike.energy,
                j,
                Dust::Scatter,
            );
        }
    }

    /// `mass` kg of sawdust of `material` at the blade `at`: merged into the laid dust heap of
    /// the same matter already lying there (as digging merges into its heap), or laid as a new
    /// heap beside the blade. Sawing a log through therefore leaves one pile, not one entity
    /// per tick.
    fn lay_sawdust(&mut self, material: &str, density: f64, mass: f64, at: DVec3) {
        let dust = Bulk {
            mass,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: 0.03,
            bulk_density: 0.35 * density,
            phase_fraction_solid: 1.0,
        };
        // The heap lies on the ground under the blade (`lay` puts it there), so it is the
        // ground point, not the blade height, the next heap must be near.
        let ground = self.ground_under(at);
        let heap = (self.items.laid.iter())
            .find(|(_, (item, centre, _))| {
                matches!(item, Item::Bulk(b)
                    if b.composition.len() == 1 && b.composition[0].0 == material)
                    && (*centre - ground).length_squared() < 0.09
            })
            .map(|(&id, _)| id);
        if let Some(id) = heap
            && let Some((Item::Bulk(lying), ..)) = self.items.laid.get_mut(&id)
        {
            lying.merge(&dust);
            self.items.laid_log.push(id);
            return;
        }
        let up = character::plumb(&self.world, at);
        self.lay(Item::Bulk(dust), at, DQuat::from_rotation_arc(DVec3::Z, up));
    }
}
