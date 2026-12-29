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
use creeer_sim::solid::work::{Contact, KerfBite};
use creeer_sim::solid::{FaceSurface, SolidBody, SolidCut, SolidHit};
mod cast;
mod entity;
mod frames;
mod lay;
mod mark;
mod print_sheet;
mod resolve;
mod shed;
pub(super) use resolve::WorkFrame;
use resolve::{Resolved, Struck};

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
    /// Local-frame shift applied by `recenter()` when a single solid stayed
    /// intact (`DVec3::ZERO` on severance or compound rebuilds).
    pub(super) recenter_shift: DVec3,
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
    /// As `Past`, of a head driven in (a blow): it wedges on the walls of a slit narrower than
    /// itself. An edge slid along its own groove (a stroke) does not.
    Driven,
    /// Past, taking the band of kerf (world) a drawn blade's work has paid for (`stroke.rs`).
    Drawn(KerfBite),
    /// `bite`: the band of kerf (world) the disc's work has paid for (ADR-0126).
    Disc {
        centre: DVec3,
        radius: f64,
        bite: KerfBite,
    },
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

    /// Pre-removal layability check (round-1 minor 6): a peel sized from
    /// `thickness` can be laid whole — bast row and its density present
    /// when the wood states one, else a usable density for chips — so a
    /// refusal leaves the mass in place instead of dropping it post-cut.
    pub(in crate::world) fn check_peel_layable(
        densities: Option<&creeer_sim::items::kit::Densities>,
        wood: &str,
        thickness: Option<f64>,
        density: f64,
    ) -> Result<(), String> {
        let bast = densities.and_then(|d| {
            let bast = d.material(wood)?.bark_material.as_deref()?;
            Some((bast.to_owned(), d.of(bast)?))
        });
        if bast.is_some() {
            return match thickness.filter(|t| *t > 0.0 && t.is_finite()) {
                Some(_) => Ok(()),
                None => Err(format!(
                    "laying bark for {wood}: its law states no bark thickness \
                     to lay the strip at"
                )),
            };
        }
        let usable = (density > 0.0 && density.is_finite())
            || densities
                .and_then(|d| d.of(wood))
                .is_some_and(|d| d > 0.0 && d.is_finite());
        if usable {
            Ok(())
        } else {
            Err(format!(
                "laying the peel of {wood}: no density for it in the packs \
                 (missing densities is a load bug, not a density)"
            ))
        }
    }

    /// The piece of `id` an aim at world `at` travelling `way` meets, with
    /// its solid (staged promotion applied, C6), world pose and the hit:
    /// a compound crown is one entity of several solids, scored by how
    /// close each piece's cast lands to the aimed point. A dragged
    /// stroke's aim resolution (ADR-00XX), judged exactly as a strike's
    /// blow is — literally the one strike resolution (`resolve_aim`:
    /// GS-5 selection, frame and scoring, with the outward fallback
    /// between the aim casts), never a copied cast sequence that can
    /// drift from it. Built members stay deferred for streams
    /// (ADR-0089): the stream ends there, while a strike still lands
    /// through the same resolution.
    pub(super) fn aim_hit(
        &mut self,
        id: EntityId,
        at: DVec3,
        way: DVec3,
    ) -> Option<(SolidBody, EntityId, DVec3, DQuat, SolidHit)> {
        let struck = match self.resolve_aim(id, at, way)? {
            Resolved::Struck(s) => s,
            Resolved::ZeroAim => return None,
        };
        let (solid, piece, frame, hit) = match *struck {
            Struck::Solid {
                piece_id,
                solid,
                frame,
                hit,
                ..
            } => (solid, piece_id, frame, hit),
            Struck::Built { .. } => return None,
        };
        let (pos, turn) = frame.pose();
        Some((solid, piece, pos, turn, hit))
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
            WorkRay::Driven,
            None,
            WorkLay::Hand,
        )
    }
}
