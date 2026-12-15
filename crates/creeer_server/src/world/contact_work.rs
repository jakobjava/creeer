//! Unified physical tool-on-matter contact work (`docs/adr/0046-unified-solid-interactions.md`).
//!
//! One handler ([`ServerWorld::work_entity`], GS-5, ADR-0071 D2) works every
//! solid entity -- a hand blow or a powered contact, on a plain solid, a
//! compound piece or a built FEA member's part solid -- through the one
//! sizing in `creeer_sim::solid::work::apply_contact_hot` (removed matter books pre-blow, S7 B1). Dispatch is by
//! registry membership only (which stored record the struck entity has in
//! [`super::solids`]/built part solids), never by material, tool or activity:
//! resolve the struck solid, cast once, size, lay the removed matter, charge
//! wear, commit, then the registry's post-commit hook (built members
//! re-slice through `after_part_cut`; compound pieces rebuild, remap their
//! node bonds and split at severed bonds, GS-6). A born compound from a fall
//! (GS-8) is ordinary compound matter here: no pre-emption, no second path —
//! a blow on its stem or a branch lands as this handler on that piece.
//! Standing trees keep their own cast in `contact_standing.rs` (GS-9/GS-11).
//! What comes off is laid by the applied cut's variant and surface (GS-2:
//! no outcome label is ever read); the edge is the locked head's under its
//! pose at the blow (GS-3), for hand and machine alike.

use super::locked_head::LockedHead;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::work::Contact;
use creeer_sim::solid::{FaceSurface, SolidBody, SolidCut, SolidHit};
mod entity;
mod lay;
mod mark;
mod print_sheet;
mod resolve;
mod shed;

/// What one handler pass did: the volume removed (m³, for the blow's
/// binding load in `strikes.rs`) and the piece count after commit (the
/// sawmill tells nearby avatars pieces lie apart when it is at least 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct WorkDone {
    pub(super) removed_m3: f64,
    pub(super) pieces: usize,
    /// The applied wedge's bite depth (m; 0 for every other cut): a
    /// streamed drag reads its next stroke's bite back from it.
    pub(super) wedge_depth_m: f64,
}

/// How the handler's cast reaches the struck solid, in the struck solid's
/// own frame: in from just behind the aimed point along the drive (the
/// hand blow's and the trip hammer's presentation), or along the feed
/// through a saw disc's centre, gated to hits inside the disc radius
/// (the powered saw's presentation). The cast geometry is presentation;
/// the sizing, laying and commit past it are the one handler's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WorkRay {
    Past,
    Disc { centre: DVec3, radius: f64 },
}

/// Where the handler lays what a contact removed. `Hand` is the hand path's
/// finishing (bark strip, flake solid or grit by the cut's surface, else
/// bulk chips at the hit). A powered contact lays its dust where the
/// machine puts it: merged into the one heap at the blade, or scattered
/// bulk at the hit (a powered peel still lays its bark). The flake solid
/// itself stays a hand finish (GS-13, `docs/future-improvements.md`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WorkLay {
    Hand,
    HeapAt(DVec3),
    Scatter,
}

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

    /// The [`Contact`] of a locked head on a solid (friction through the
    /// solid): profile and hardness locked at the swing's start, pair
    /// friction resolved on the workpiece it actually meets.
    pub(super) fn locked_contact_solid(
        &self,
        locked: &LockedHead,
        energy: f64,
        impulse: f64,
        solid: &SolidBody,
        aim: DVec3,
        edge: DVec3,
    ) -> Contact {
        Contact {
            profile: locked.profile,
            hardness_pa: locked.hardness_pa,
            friction: self.tool_friction_solid(&locked.material, solid),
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

    /// The piece of `id` an aim at world `at` travelling `way` meets, with
    /// its solid (staged promotion applied, C6), world pose and the hit:
    /// a compound crown is one entity of several solids, scored by how
    /// close each piece's cast lands to the aimed point. A dragged
    /// stroke's aim resolution (ADR-00XX), judged exactly as a strike's
    /// blow is: the same casts, the same promotion, or no engagement.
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

    /// The one strike handler on any solid entity (GS-5): resolve the
    /// struck solid, cast in from behind `at` along `way`, size the contact
    /// (`energy` J, `impulse` N·s, head `locked`) through `apply_contact_hot`,
    /// lay what came off, charge the head's wear, commit, then the
    /// registry's post-commit hook. `by` is who is told of the outcome
    /// (none for a machine blow, which tells nobody) -- it selects no
    /// physics: a machine contact (`by == None`, reached through
    /// `work_entity_ray` with its disc/past presentation) works the same
    /// matter by the same law as a hand blow. Returns what the pass did,
    /// or `None` where nothing workable was presented to strike.
    pub(super) fn work_entity(
        &mut self,
        by: Option<EntityId>,
        id: EntityId,
        (at, way): (DVec3, DVec3),
        (energy, impulse, locked): (f64, f64, &LockedHead),
    ) -> Option<WorkDone> {
        self.work_entity_ray(
            by,
            id,
            at,
            way,
            energy,
            impulse,
            locked,
            WorkRay::Past,
            None,
            WorkLay::Hand,
        )
    }
}
