//! Unified physical tool-on-matter contact work (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! One authoritative pipeline handles standing trees, felled logs, loose wood, carved solids,
//! brittle rocks, and powered circular saws via [`creeer_sim::solid::work::apply_contact`]:
//! - Zero mode menus; what the contact does emerges from tool profile, blade alignment,
//!   surface type, and material grain, and the applied cut's geometry (its variant and the
//!   surface it leaves) decides what removed matter is laid — bark, a flake or grit, or
//!   bulk chips (GS-2: no outcome label is ever read).
//! - Standing trees lazily promote their lower curved trunk (using `trees::spine::mesh_turn` —
//!   zero straightening pop!) and fall naturally when the plastic stress block of what is left
//!   is spent (`CrossSection::utilisation >= 1.0`, ADR-0047).
//! - Consistent Archard tool wear and attenuated binding force across every strike.

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::work::Contact;
use creeer_sim::solid::{FaceSurface, SolidBody, SolidCut, SolidHit};
mod lay;
mod mark;

impl ServerWorld {
    /// Pair friction of a head of material `head` on workpiece `workpiece` from
    /// the pack table; 0 (a frictionless edge) only where no pack data loaded.
    pub(super) fn tool_friction(&self, head: &str, workpiece: &str) -> f64 {
        self.items
            .densities
            .as_ref()
            .and_then(|d| d.friction(head, workpiece))
            .unwrap_or(0.0)
    }

    /// Pair friction of a head on a solid: through its dominant
    /// constituent (item 2 — a synthesised casting id names no pair).
    pub(super) fn tool_friction_solid(&self, head: &str, solid: &SolidBody) -> f64 {
        self.items
            .densities
            .as_ref()
            .and_then(|d| d.friction_for_solid(head, solid))
            .unwrap_or(0.0)
    }

    /// The [`Contact`] of a swing's locked head (W3-4) at `energy` (J) on
    /// `workpiece`, travelling `aim` with edge `edge`: profile and hardness
    /// locked at the swing's start, pair friction resolved here on the
    /// workpiece it actually meets. The one striking source: the held
    /// entity's head piece, never a catalogue row.
    pub(super) fn locked_contact(
        &self,
        locked: &LockedHead,
        energy: f64,
        impulse: f64,
        workpiece: &str,
        aim: DVec3,
        edge: DVec3,
    ) -> Contact {
        Contact {
            profile: locked.profile,
            hardness_pa: locked.hardness_pa,
            friction: self.tool_friction(&locked.material, workpiece),
            aim_dir: aim,
            edge_dir: edge,
            energy_j: energy,
            impulse_n_s: impulse,
        }
    }

    /// Tags a freshly built `body` of `material` with its pack self friction and
    /// law restitution (the kernel's untagged fallback stays where data is absent).
    pub(crate) fn tag_surface(&self, body: &mut Body, material: &str) {
        if let Some(d) = &self.items.densities {
            d.tag(body, material);
        }
    }

    /// The workpiece law of `material` from pack data, or `None` where the packs
    /// carry none (a loose ground, or no densities loaded): the strike is then
    /// refused with a note, never panicked on (a shipped pack's missing law is
    /// a validator error at load, not a runtime surprise).
    pub(super) fn workpiece_law(&self, material: &str) -> Option<creeer_materials::MatterLaw> {
        self.items.densities.as_ref().and_then(|d| d.law(material))
    }

    /// The piece of `id` an aim at world `at` travelling `way` meets, with
    /// its solid (staged promotion applied, C6), world pose and the hit:
    /// a compound crown is one entity of several solids, scored by how
    /// close each piece's cast lands to the aimed point. Shared by the
    /// strike handler and a dragged stroke (ADR-00XX): one aim
    /// resolution, judged identically however the contact arrived.
    pub(super) fn aim_hit(
        &mut self,
        id: EntityId,
        at: DVec3,
        way: DVec3,
    ) -> Option<(SolidBody, EntityId, DVec3, DQuat, SolidHit)> {
        if self.is_compound(id) {
            let mut best: Option<(f64, EntityId, SolidBody, DVec3, DQuat, SolidHit)> = None;
            for (pid, _, _) in super::solids::compound_pieces(&self.solids, id) {
                let (Some(sol), Some((ppos, pturn))) = (
                    self.solids.bodies.get(&pid).cloned(),
                    self.piece_world_pose(pid),
                ) else {
                    continue;
                };
                let pinv = pturn.conjugate();
                let p_aim = (pinv * way).normalize_or(DVec3::NEG_Z);
                let p_at = pinv * (at - ppos);
                let Some(h) = sol
                    .raycast(p_at - p_aim * 0.45, p_aim, 1.5)
                    .or_else(|| sol.raycast(p_at - p_aim * 0.8, p_aim, 2.5))
                else {
                    continue;
                };
                let score = (ppos + pturn * h.point - at).length();
                if best.as_ref().is_none_or(|(s, _, _, _, _, _)| score < *s) {
                    best = Some((score, pid, sol, ppos, pturn, h));
                }
            }
            let (_, pid, sol, ppos, pturn, h) = best?;
            Some((sol, pid, ppos, pturn, h))
        } else {
            // Staged promotion (C6): transform with the effective orientation
            // (`body * align`); nothing persists unless a changed cut commits.
            let (sol, align) = self.ensure_solid(id)?;
            let idx = self.index(id)?;
            let s = &self.world.bodies[idx].structure;
            let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
            let inv = turn.conjugate();
            let aim_local = (inv * way).normalize_or(DVec3::NEG_Z);
            let at_local = inv * (at - pos);
            let hit = sol
                .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
                .or_else(|| sol.raycast(at_local - aim_local * 0.8, aim_local, 2.5))?;
            Some((sol, id, pos, turn, hit))
        }
    }

    /// The workpiece law of a solid: its synthesised alloy law where it
    /// was born from a pool (G3.2 S6), else its material row's — the one
    /// solid-law read every strike path shares.
    pub(super) fn workpiece_law_solid(
        &self,
        solid: &SolidBody,
    ) -> Option<creeer_materials::MatterLaw> {
        self.items
            .densities
            .as_ref()
            .and_then(|d| d.law_for_solid(solid))
    }

    /// The one strike handler on any dynamic body, grained or grainless
    /// alike: the struck material's law decides what the contact does
    /// through the one sizing in `apply_contact`, and what comes off is
    /// laid by the applied cut's variant and surface below. `by` is the
    /// striker told of the outcome
    /// (none for a machine blow, which tells nobody and takes no
    /// crowned/member pre-emptions). Returns the volume removed.
    pub(super) fn work_body(
        &mut self,
        by: Option<EntityId>,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, impulse, locked): (f64, f64, &LockedHead),
    ) -> Option<f64> {
        // Hand strikes only: a built FEA member pre-empts the generic path
        // (re-sliced from its part solid, W3-10). A felled crown needs no
        // pre-emption: its stem and branches are born solids, struck like
        // any solid (W3-7).
        if let Some(by) = by
            && let Some(vol) =
                self.strike_built_member(by, id, (at, way), (energy, impulse, locked))
        {
            return Some(vol);
        }
        // Workable matter (already a SolidBody - a felled stem or branch
        // included - or a loose solid piece): any material. Containers
        // (hollow pieces) stay unworked.
        let workable = self.solids.bodies.contains_key(&id)
            || self.items.bodies.get(&id).is_some_and(
                |item| matches!(item, Item::Piece(p, inside) if inside.is_empty() && p.wall == 0.0),
            );
        if !workable {
            return None;
        }

        // The piece struck and its world pose (the one aim-hit resolution
        // `aim_hit` below shares with a dragged stroke's contact).
        let (solid, piece_id, pos, turn, hit) = self.aim_hit(id, at, way)?;
        // The struck body's velocity at the piece's origin (a flake split
        // off below inherits its parent's motion there, LAWS 3).
        let (vel, spin) = match self.index(id) {
            Some(idx) => {
                let s = &self.world.bodies[idx].structure;
                let spin = s.angular_velocity[0];
                (s.velocity[0] + spin.cross(pos - s.position[0]), spin)
            }
            None => (DVec3::ZERO, DVec3::ZERO),
        };
        // A marker point's contact lays a mark and works no matter:
        // before the workpiece law (a mark needs a surface, not a
        // fracture law) and before any cut sizing (`contact_work/mark.rs`).
        if let Some(style) = locked.mark_style {
            return self.lay_mark_contact(by, piece_id, solid, hit, style, false);
        }
        let inv = turn.conjugate();
        let grain = solid.grain.unwrap_or(DVec3::Z);
        // The blow's edge (GS-3): locked head's edge axis under the held tool's pose, in this body's frame; rolling turns it along/across grain. No wedge edge: across grain, as before. Sizing projects it square to the drive.
        let perp_grain = grain
            .cross(hit.normal)
            .normalize_or(hit.normal.any_orthonormal_vector());
        let edge_local = self
            .locked_edge_world(locked)
            .map(|w| inv * w)
            .unwrap_or(perp_grain);

        let Some(law) = self.workpiece_law_solid(&solid) else {
            if let Some(by) = by {
                self.note(by, format!("no material data for {}", solid.material));
            }
            return Some(0.0);
        };
        // One emission path for hand, powered and dragged contacts
        // (item 5): the shared `emit_contact` sizes, commits and tells
        // the cut; this handler keeps only what is hand-specific —
        // the locked head's wear, the flake/grit laying switch below
        // (`Dust::None`: removed matter is laid whole by cut here).
        let material_name = solid.material.clone();
        let density = solid.density;
        let parent_heat = solid.heat;
        let emitted = match self.emit_contact(
            piece_id,
            super::mech_saw::Ray::Past {
                at_w: at,
                dir_w: way,
            },
            locked.profile,
            &locked.material,
            turn * edge_local,
            energy,
            impulse,
            super::mech_saw::Dust::None,
            0.0,
        ) {
            Ok(e) => e,
            Err(why) => {
                if let Some(by) = by {
                    self.note(by, why.into());
                }
                return Some(0.0);
            }
        };
        if !emitted.changed {
            return Some(0.0);
        }
        let super::mech_saw::Emitted {
            count,
            removed_m3,
            wear_m3,
            cut,
            changed: _,
        } = emitted;
        let removed_mass = removed_m3 * density;

        // Archard wear on the working head (sized in `apply_contact`).
        if let Some(entity) = locked.entity {
            self.wear_head(entity, wear_m3);
        }

        // What came off, conserved whole, keyed on the applied cut and
        // the surface it leaves (GS-2, never an outcome label): a peel
        // cut lays its bark strip, a plane cut leaving a flaked face
        // lays a flake solid or grit, anything else lays bulk chips.
        let hit_world = pos + turn * hit.point;
        let mut chip_note: Option<String> = None;
        if let SolidCut::Peel { radius, .. } = &cut {
            self.lay_bark_strips(
                &material_name,
                removed_mass,
                hit_world,
                *radius,
                Some(density),
            );
        } else if matches!(
            cut,
            SolidCut::Plane {
                surface: FaceSurface::Flaked,
                ..
            }
        ) {
            // The removed mass whole, at the hit in the (edge, across,
            // normal) frame: a flake solid of exactly the removed volume
            // where the stone's grains hold its margin, else grit.
            use creeer_sim::solid::{SolidBase, SolidBody};
            let n_w = (turn * hit.normal).normalize_or(DVec3::Z);
            let e0 = turn * edge_local;
            let e_w = (e0 - n_w * e0.dot(n_w)).normalize_or(n_w.any_orthonormal_vector());
            let a_w = n_w.cross(e_w);
            let grain = law.grain_size.unwrap_or(0.0);
            // The flake the removed volume was, L × 0.8L × 0.2L: ellipsoid
            // volume (π/6)·0.16·L³, and a lump cell measures its
            // ellipsoid's volume, so a lump of these proportions has
            // exactly the removed mass.
            let flake_len =
                creeer_math::det::cbrt(removed_m3 / (std::f64::consts::PI / 6.0 * 0.16));
            let crumbles =
                grain > 0.1 * 0.2 * flake_len || removed_m3 < creeer_sim::solid::clip::MIN_CELL_VOL;
            let mut note = None;
            if !crumbles {
                let half = DVec3::new(flake_len * 0.5, flake_len * 0.4, flake_len * 0.1);
                let mut flake = SolidBody::from_base(
                    SolidBase::Lump {
                        half,
                        surface: FaceSurface::Natural,
                    },
                    &material_name,
                    density,
                    None,
                );
                // The flake is the parent's own matter severed (the cut
                // above already removed its mass from the parent): heat
                // state is intensive, so inheriting it unchanged scales
                // the carried enthalpy by the flake's mass share exactly
                // as `heat_state::enthalpy_joules` books severed matter
                // (G3.2 step 2; a cold-born flake invented the removal).
                flake.heat = parent_heat;
                flake.alloy = solid.alloy.clone();
                flake.cooling_rate_k_s = solid.cooling_rate_k_s;
                let spot = hit_world + n_w * (flake_len * 0.1 + 0.01) + a_w * 0.05;
                let fturn = DQuat::from_mat3(&creeer_math::glam::DMat3::from_cols(e_w, a_w, n_w))
                    .normalize();
                if let Some(mut body) = super::solids::body_for_solid(
                    &flake,
                    spot,
                    fturn,
                    self.items.densities.as_ref(),
                ) {
                    body.structure.velocity[0] = vel + spin.cross(spot - pos);
                    body.structure.angular_velocity[0] = spin;
                    body.solver.reset_history(&body.structure);
                    let piece = creeer_sim::making::piece_of(&flake, grain);
                    let fid = self.add_unlifted(body);
                    self.solids.bodies.insert(fid, flake);
                    note = Some(format!(
                        "a flake came off: {}",
                        creeer_sim::items::kit::describe(&Item::Piece(piece, Vec::new()))
                    ));
                }
            }
            chip_note = Some(note.unwrap_or_else(|| {
                self.lay_bulk_composition(
                    &self.composition_of(&solid),
                    density,
                    removed_mass,
                    hit_world,
                    grain,
                    0.6,
                    800.0,
                    0.12,
                );
                "it crumbled to grit".to_owned()
            }));
        } else if removed_mass > 0.0 {
            // Any removal lays its matter whole, however small: the solid
            // has lost the volume either way (LAWS 3).
            self.lay_bulk_composition(
                &self.composition_of(&solid),
                density,
                removed_mass,
                hit_world,
                0.03,
                0.35,
                2700.0,
                0.0,
            );
        }

        // The emission already committed (chip splits told whole-shape
        // inside it, as here before). A stone chip's own note (a
        // flake/grit laid above) takes precedence over the seen note.
        // The note tells what is seen — the pieces lying apart, the
        // groove/split/kerf/hole there, the strip that came off — from
        // the applied cut's variant and surface and the piece count,
        // never an activity name (LAWS 7/8, GS-2). No Flaked arm: the
        // flake/grit branch above always sets `chip_note`, which takes
        // precedence; sizing never returns `Sever`, so the wildcard
        // covers any remaining variant with the same seen note.
        let msg = chip_note.unwrap_or_else(|| match (&cut, count) {
            (SolidCut::Peel { .. }, _) => "a bark strip came off".into(),
            (_, n) if n >= 2 => format!("{n} pieces lie apart"),
            (SolidCut::Wedge { .. }, _) => "the groove deepens".into(),
            (
                SolidCut::Plane {
                    surface: FaceSurface::Split,
                    ..
                },
                _,
            ) => "a split runs along the grain".into(),
            (SolidCut::Plane { .. }, _) => "the kerf deepens".into(),
            (SolidCut::Bore { .. }, _) => "a hole runs into it".into(),
            (_, _) => "the pieces lie apart".into(),
        });
        if let Some(by) = by {
            self.note(by, msg);
        }
        Some(removed_m3)
    }
}
