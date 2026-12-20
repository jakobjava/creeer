//! Small things at rest are scenery (G1.6, ADR-0030 amended): an item that lies still on the
//! ground (a flake, a pebble, a stick, the core a blow left) is no physics body but laid where it
//! lies, as the scatter's stones are: no cost per tick, drawn and aimed at by clients, picked up
//! and struck like them. What breaks off in a blow is laid at once, and a small item body that
//! comes to rest is laid. (As bodies, centimetre flakes settling on the terrain took 50–190
//! Newton iterations a tick each, and a few of them froze the game.)

use super::*;
use creeer_math::glam::DQuat;
use creeer_net::message::Laid;
use creeer_sim::items::{Form, Item};

/// The longest an item laid at rest may be (m): larger ones stay bodies, to be walked into.
pub const LAID_LARGEST: f64 = 0.3;
/// Laid items' ids are apart from the scatter's (which use 49 bits).
const LAID: u64 = 1 << 63;

/// An item's box in its own frame: its half extents.
pub(super) fn half(item: &Item) -> DVec3 {
    match item {
        Item::Piece(p, _) => match p.form {
            Form::Block { size } | Form::Lump { size } => size * 0.5,
            Form::Ball { radius } => DVec3::splat(radius),
            Form::Rod { radius, length } => DVec3::new(length * 0.5, radius, radius),
        },
        Item::Made(a) => {
            let (lo, hi) = a.bounds();
            (hi - lo) * 0.5
        }
        Item::Bulk(b) => DVec3::splat(0.5 * creeer_math::det::cbrt(b.volume())),
    }
}

impl ServerWorld {
    /// Lays `item` on the ground under `near`, turned by `turn`: its id.
    pub(crate) fn lay(&mut self, item: Item, near: DVec3, turn: DQuat) -> u64 {
        let ground = self.ground_under(near);
        let up = character::plumb(&self.world, ground);
        let h = half(&item);
        let local = turn.conjugate() * up;
        let height = local.abs().dot(h);
        let id = LAID | self.items.next_laid;
        self.items.next_laid += 1;
        self.items
            .laid
            .insert(id, (item, ground + up * height, turn));
        self.items.laid_log.push(id);
        id
    }

    /// Item body `id` laid where it is, as it is turned.
    pub(super) fn lay_body(&mut self, id: EntityId) {
        let Some(i) = self.index(id) else { return };
        let s = &self.world.bodies[i].structure;
        let (at, turn) = (s.position[0], s.orientation[0]);
        let was_deadwood = self.items.deadwood.remove(&id);
        if let Some(item) = self.remove_item(id) {
            let laid_id = self.lay(item, at, turn);
            if was_deadwood {
                self.items.deadwood_laid.insert(laid_id);
            }
        }
    }

    /// After the step: every small item body that has come to rest, and nobody holds, is laid.
    pub(super) fn lay_resting(&mut self) {
        let resting: Vec<EntityId> = (self.items.bodies.iter())
            .filter(|(id, item)| {
                let small = item.extents().is_some_and(|e| e[0] <= LAID_LARGEST);
                let still = (self.index(**id)).is_some_and(|i| self.world.bodies[i].sleep.asleep);
                // Hot-site matter stays a body while its site lives (the
                // held/aimed precedent): a laid crucible would leave the
                // matter the site steps, and laying clamps to the terrain
                // in any case. Membership is derived (hot_site_discover).
                small
                    && still
                    && !self.in_hands(**id)
                    && !self.aimed_at(**id)
                    && !self.bind_involves(**id)
                    && !self.chamber_matter(**id)
                    && !self.hot_site_member(**id)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in resting {
            self.lay_body(id);
        }
    }

    /// The items laid since the first `told` the log holds, as clients draw them, and how long
    /// the log is now.
    pub fn laid_since(&self, told: usize) -> (Vec<Laid>, usize) {
        let new = (self.items.laid_log.get(told..).unwrap_or_default().iter())
            .filter_map(|id| {
                let (item, centre, turn) = self.items.laid.get(id)?;
                let colour = if self.items.deadwood_laid.contains(id) {
                    self.items
                        .densities
                        .as_ref()
                        .and_then(|d| d.token_colour("timber_weathered"))
                        .unwrap_or([0x5e, 0x4f, 0x3f])
                } else {
                    (item.head())
                        .and_then(|h| self.items.densities.as_ref()?.colour(&h.material))
                        .unwrap_or([128, 120, 110])
                };
                Some(Laid {
                    id: *id,
                    centre: *centre,
                    turn: *turn,
                    half: half(item),
                    colour,
                    word: creeer_sim::items::kit::word(item).into(),
                    mass: item.mass(),
                    material: item.head().map_or_else(String::new, |h| h.material.clone()),
                    parts: match item {
                        Item::Made(a) => {
                            let (lo, hi) = a.bounds();
                            let d = self.items.densities.as_ref();
                            super::item_bodies::parts(a, (lo + hi) * 0.5, |m| d?.colour(m))
                        }
                        _ => Vec::new(),
                    },
                })
            })
            .collect();
        (new, self.items.laid_log.len())
    }
}

impl ServerWorld {
    /// What item body `id` is, if it is one (`ItemLook`): a made thing's pieces about its centre,
    /// and where a hand holds it there (at its balance on the haft: G1.10).
    pub fn item_look(&self, id: EntityId) -> Option<creeer_net::message::ItemLook> {
        let item = self.items.bodies.get(&id)?;
        let mut look = creeer_net::message::ItemLook {
            word: creeer_sim::items::kit::word(item).to_owned(),
            parts: Vec::new(),
            mass: item.mass(),
            grip: None,
            swing: None,
            drag_engages: item.head().is_some_and(|head| {
                creeer_sim::items::engages_drag(
                    &head.contact(),
                    head.working.as_ref().and_then(|w| w.mark_style()),
                )
            }),
        };
        // As swung, so clients time a made tool's drawn swing and blow sound by this
        // item's own swing (the server's), never the catalogue axe's.
        look.swing = item.swinging().map(|s| creeer_net::message::SwingParams {
            mass: s.mass,
            gyration: s.gyration,
            carry: s.carry,
            strike: s.strike,
            head: item.head().map_or(s.mass, |p| p.mass()),
        });
        if let Item::Made(a) = item {
            let (_, centroid) = super::item_bodies::made_hull(a);
            let d = self.items.densities.as_ref();
            // Name an exact catalogue assembly on replication. A custom build
            // keeps the generic inventory word. No action depends on this label.
            if let Some(densities) = d
                && let Some(recipe) = self.tools.iter().find(|r| {
                    (r.mass - look.mass).abs() < 1e-8 && r.item(densities).as_ref() == Ok(item)
                })
            {
                look.word = recipe.name.replace('_', " ");
            }
            look.parts = super::item_bodies::parts(a, centroid, |m| d?.colour(m));
            look.grip = Some(DVec3::X * a.swinging().carry - centroid);
        }
        Some(look)
    }

    /// The pieces item body `id` is drawn as, if it is made of pieces.
    pub fn drawn_parts(&self, id: EntityId) -> Option<Vec<creeer_net::message::Part>> {
        self.item_look(id)
            .map(|l| l.parts)
            .filter(|p| !p.is_empty())
    }

    /// Tells avatar `by`'s player what came of what they did.
    pub(super) fn note(&mut self, by: EntityId, note: String) {
        self.items.notes.push((by, note));
    }

    /// The notes since the last call: for whom, and what.
    pub fn take_notes(&mut self) -> Vec<(EntityId, String)> {
        std::mem::take(&mut self.items.notes)
    }
}
