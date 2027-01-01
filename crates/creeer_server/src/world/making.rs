//! Making by hand in the world (G1.6d, ADR-0030; peel and bind as contacts
//! since GS-14, ADR-0071 D2g): a made thing whose binding a blow overcomes
//! comes apart. Peeling bark is an ordinary graze strike on the piece (the
//! generic contact path lays the species' own bast), and binding a head to
//! a haft is a fastening contact entered in the timed joining queue
//! (`building_bind.rs`) — no outcome commands remain here. What stays is
//! the shared reading of held things and pocket bast by law and extents.

use super::*;
use creeer_net::message::ItemView;
use creeer_sim::items::{Item, Piece};
use creeer_sim::making;

/// How long a blow's contact lasts (s): a few milliseconds for stone or steel on wood or stone,
/// so its peak force is about its impulse over this.
pub(super) const CONTACT: f64 = 0.002;

impl ServerWorld {
    /// A blow whose peak force on the head is `force` (N) by what avatar `by` holds: if a made
    /// thing's binding gives, it comes apart.
    /// `force` (N) on `entity`'s head: if its binding gives, it comes apart.
    /// Charged to the entity locked at the swing's start (`by` hears of it);
    /// only let go of if the hands still hold it.
    pub(super) fn binding_bears(&mut self, by: EntityId, entity: EntityId, force: f64) {
        let Some(Item::Made(made)) = self.items.bodies.get(&entity) else {
            return;
        };
        let force = force * making::binding_share(made);
        if force <= made.hold {
            return;
        }
        let why = format!(
            "the binding gave: a blow of {:.1} kN on its {:.1} kN",
            force / 1e3,
            made.hold / 1e3
        );
        let at = self.index(entity).map_or_else(
            || self.hands_point(by),
            |i| self.world.bodies[i].structure.position[0],
        );
        if self.carried(by) == Some(entity) {
            self.let_go(by);
        }
        if let Some(Item::Made(made)) = self.remove_item(entity) {
            let up = character::plumb(&self.world, at);
            let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
            for (k, piece) in making::apart(*made).into_iter().enumerate() {
                #[allow(clippy::cast_precision_loss)] // a few
                let along = side * (0.15 * k as f64);
                self.lay(
                    piece,
                    at + along,
                    creeer_math::glam::DQuat::from_rotation_arc(DVec3::Z, up),
                );
            }
        }
        self.note(by, format!("{why}: it came apart"));
    }

    /// Solid entity `id` as a piece, if it is a solid: the piece its shape
    /// gives it (`making::piece_of`, same mass), so a chipped core, a flake
    /// or a peeled branch solid can be held, swung or bound as the piece it
    /// is (GS-14: a held branch promoted by a peel strike stays holdable).
    pub(super) fn solid_piece(&self, id: EntityId) -> Option<Item> {
        let solid = self.solids.bodies.get(&id)?;
        let grain = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law_for_solid(solid))
            .map_or(0.0, |law| law.grain_size.unwrap_or(0.0));
        Some(Item::Piece(
            creeer_sim::making::piece_of(solid, grain),
            Vec::new(),
        ))
    }

    /// Entity `id` as a piece: its item piece, or the piece a solid of that
    /// entity is — the one piece reading binding contacts use for a haft
    /// in the hands and a head aimed at, by shape and mass, never form kind.
    pub(super) fn entity_piece(&self, id: EntityId) -> Option<Piece> {
        match self.items.bodies.get(&id) {
            Some(Item::Piece(p, _)) => Some(p.clone()),
            _ => match self.solid_piece(id) {
                Some(Item::Piece(p, _)) => Some(p),
                _ => None,
            },
        }
    }

    /// What avatar `by` holds as an item: its item body, or the piece a
    /// held solid (a chipped core, a flake, a peeled branch) is as a piece —
    /// the one held reading for swinging, locking and binding.
    pub(super) fn held_item(&self, by: EntityId) -> Option<Item> {
        let held = self.carried(by)?;
        self.items
            .bodies
            .get(&held)
            .cloned()
            .or_else(|| self.solid_piece(held))
    }

    /// What avatar `by` holds, as it is told: wood that is no rod and no board is worked timber. (It
    /// was a stone: a cog, 2026-12-31.)
    pub(super) fn in_hand(&self, by: EntityId, mut told: ItemView) -> ItemView {
        let solid = self.carried(by).and_then(|l| self.solids.bodies.get(&l));
        if told.word == "stone" && solid.is_some_and(|s| s.grain.is_some()) {
            told.word = "worked timber".into();
        }
        told
    }

    /// Whether `piece` is bast by law: some material row in the packs names
    /// it as its `bark_material` (the peeled inner bark of a bark-bearing
    /// wood). No name or shape is consulted (GS-14; formerly a strip-shape
    /// test): any bast piece, whatever its form, winds.
    pub(super) fn is_bast(&self, piece: &Piece) -> bool {
        let Some(d) = self.items.densities.as_ref() else {
            return false;
        };
        d.materials()
            .all()
            .iter()
            .any(|m| m.bark_material.as_deref() == Some(piece.material.as_str()))
    }

    /// Whether `item` gives in the fingers, so that it folds into a pocket: fresh bast does.
    pub(super) fn is_soft(&self, item: &Item) -> bool {
        matches!(item, Item::Piece(p, _) if self.is_bast(p))
    }

    /// Avatar `by`'s pocket bast pieces, in pocket order: each with its
    /// pocket and place, for a lashing or a binding wound from the pockets.
    pub(super) fn pocket_bast(&self, by: EntityId) -> Vec<(usize, usize, Piece)> {
        let mut out = Vec::new();
        if let Some(pockets) = self.items.pockets.get(&by) {
            for (p, s) in pockets.iter().enumerate() {
                for (k, i) in s.items.iter().enumerate() {
                    if let Item::Piece(piece, _) = i
                        && self.is_bast(piece)
                    {
                        out.push((p, k, piece.clone()));
                    }
                }
            }
        }
        out
    }

    /// A bast piece in avatar `by`'s pockets (its pocket and place): to lash with (G2.3).
    pub(super) fn find_pocket_strip(&self, by: EntityId) -> Option<(usize, usize)> {
        self.pocket_bast(by).first().map(|(p, k, _)| (*p, *k))
    }

    /// What avatar `by` holds, made into `item`: the old put down, the new taken in the hands.
    pub(super) fn swap_held(&mut self, by: EntityId, item: Item) -> Result<(), String> {
        let held = self.carried(by).ok_or("nothing in hand")?;
        self.let_go(by);
        self.remove_item(held);
        self.put_in_hands(by, item)
    }
}
