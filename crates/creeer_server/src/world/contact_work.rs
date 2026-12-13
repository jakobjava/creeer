//! Unified physical tool-on-matter contact work (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! One authoritative pipeline handles standing trees, felled logs, loose wood, carved solids,
//! brittle rocks, and powered circular saws via [`creeer_sim::solid::work::apply_contact`]:
//! - Zero mode menus; action (notch, cleave, saw, peel, bore, chip) emerges from tool profile,
//!   blade alignment, surface type, and material grain.
//! - Standing trees lazily promote their lower curved trunk (using `trees::spine::mesh_turn` —
//!   zero straightening pop!) and fall naturally when the plastic stress block of what is left
//!   is spent (`CrossSection::utilisation >= 1.0`, ADR-0047).
//! - Consistent Archard tool wear and attenuated binding force across every strike.

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::work::{Contact, WorkKind, apply_contact};
use creeer_sim::solid::{SolidBody, SolidHit};

/// Minimum Vickers hardness ratio (`tool / rock`) required to chip/knap brittle stone
/// (granite/limestone hammerstones & steel hammers knap chert; soft wood sticks cannot).
pub(super) const HARDNESS_RATIO: f64 = 0.25;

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

    /// Unified strike handler on any dynamic body (`SolidBody`, felled log, loose wooden piece,
    /// built member, or brittle stone). Returns `Some(volume_removed)` if handled as matter work.
    pub(super) fn contact_body(
        &mut self,
        by: EntityId,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, impulse, locked): (f64, f64, &LockedHead),
    ) -> Option<f64> {
        // 1. Built FEA structure member: cut member cleanly. (A felled crown needs no
        //    pre-emption: its stem and branches are born solids, struck like any solid.)
        // 2. Workable solid below.
        if let Some(vol) = self.cut_member(by, id, at, (energy, locked)) {
            return Some(vol);
        }
        // 3. Workable solid (already a SolidBody — a felled stem or branch included — or a
        //    loose wooden Item::Piece awaiting promotion).
        let is_wood_workable = self
            .solids
            .bodies
            .get(&id)
            .is_some_and(|s| s.grain.is_some())
            || self.items.bodies.get(&id).is_some_and(|item| {
                matches!(item, Item::Piece(p, inside) if inside.is_empty() && p.wall == 0.0
                    && self.items.densities.as_ref().is_some_and(|d| d.is_wood(&p.material)))
            });
        if !is_wood_workable {
            return None;
        }

        // The piece struck and its world pose. A compound crown is one entity
        // of several solids: the piece is whichever solid's surface the aimed
        // point lies on (its own cast, as the single solid's below), scored by
        // how close its cast lands to the aimed point.
        let (mut solid, piece_id, pos, turn, hit) = if self.is_compound(id) {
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
            (sol, pid, ppos, pturn, h)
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
            (sol, id, pos, turn, hit)
        };
        let inv = turn.conjugate();
        let aim_local = (inv * way).normalize_or(DVec3::NEG_Z);

        let grain = solid.grain.unwrap_or(DVec3::Z);
        let turned = self.blade_turned(by);
        // Compute natural blade orientation in body-local space:
        // turned == false -> across grain; turned == true -> along grain (cleave / rip planks!).
        let perp_grain = grain
            .cross(hit.normal)
            .normalize_or(hit.normal.any_orthonormal_vector());
        let edge_local = if turned { grain } else { perp_grain };

        let Some(law) = self.workpiece_law(&solid.material) else {
            self.note(by, format!("no material data for {}", solid.material));
            return Some(0.0);
        };
        let contact = self.locked_contact(
            locked,
            energy,
            impulse,
            &solid.material,
            aim_local,
            edge_local,
        );
        let outcome = match apply_contact(&mut solid, &law, hit, &contact) {
            Ok(o) => o,
            Err(why) => {
                self.note(by, why.into());
                return Some(0.0);
            }
        };
        if !outcome.changed {
            return Some(0.0);
        }
        let cut_msg = outcome.cut.clone();
        let material_name = solid.material.clone();
        let density = solid.density;
        let removed_mass = outcome.removed_m3 * density;

        // Archard wear on the working head (sized in `apply_contact`).
        if let Some(entity) = locked.entity {
            self.wear_head(entity, outcome.wear_m3);
        }

        // Spawn conserved wood chips / sawdust or peeled bark strip.
        let hit_world = pos + turn * hit.point;
        if outcome.kind == WorkKind::Peel {
            self.lay_bark_strip(&material_name, removed_mass, hit_world);
        } else if removed_mass > 1e-4 {
            self.lay_wood_chips(&material_name, density, removed_mass, hit_world);
        }

        // A chip split off after the cut: told as the whole shape (one cut message follows one
        // revision). A compound piece's commit re-tells its whole kind instead.
        let told = outcome.chips.is_empty().then_some(cut_msg);
        let count = self.commit_solid(piece_id, solid, told);
        let msg = match (outcome.kind, count) {
            (WorkKind::Cleave, n) if n >= 2 => format!("cleaved along grain into {n} pieces"),
            (WorkKind::Cleave, _) => "split deepening along grain".into(),
            (WorkKind::Saw, n) if n >= 2 => format!("sawn through into {n} pieces"),
            (WorkKind::Saw, _) => "saw kerf deepened".into(),
            (WorkKind::Peel, _) => "peeled bark".into(),
            (WorkKind::Notch, n) if n >= 2 => format!("cut through into {n} pieces"),
            (WorkKind::Notch, _) => "notch carved".into(),
            (WorkKind::Bore, _) => "hole bored".into(),
            (WorkKind::Chip, _) => "chipped".into(),
        };
        self.note(by, msg);
        Some(outcome.removed_m3)
    }

    /// Lays `mass` kg of wood chips/sawdust of `material` at `at`.
    pub(super) fn lay_wood_chips(&mut self, material: &str, density: f64, mass: f64, at: DVec3) {
        if mass <= 0.0 {
            return;
        }
        let chips = Item::Bulk(Bulk {
            mass,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: 0.03,
            bulk_density: 0.35 * density,
        });
        let up = character::plumb(&self.world, at);
        self.lay(chips, at, DQuat::from_rotation_arc(DVec3::Z, up));
    }

    /// Lays a real mass-conserving bark strip peeled from wood at `at`.
    pub(super) fn lay_bark_strip(&mut self, _wood: &str, mass: f64, at: DVec3) {
        let bast_name = "spruce_bast";
        let rho = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.of(bast_name))
            .unwrap_or(450.0);
        let vol = (mass / rho).max(1e-5);
        let width = 0.07;
        let thick = creeer_sim::making::BARK;
        let length = (vol / (width * thick)).clamp(0.25, 1.10);
        // The clamped length changes the block volume: size the strip's
        // density so its mass is exactly the peeled mass (LAWS 3 — the
        // clamp alone created/destroyed grams per peel, measured on the
        // piece-by-piece ledger).
        let rho = mass / (length * width * thick);
        let strip = Item::Piece(
            Piece::solid(
                bast_name,
                rho,
                Form::Block {
                    size: DVec3::new(length, width, thick),
                },
            ),
            Vec::new(),
        );
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        self.lay(
            strip,
            at + side * 0.18 + up * 0.08,
            DQuat::from_rotation_arc(DVec3::Z, up),
        );
    }
}
