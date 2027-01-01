//! What changes the world a client draws, held until it draws the tick it changed at
//! (2026-10-28, the user: "when you take the branches off a tree the tree flashes").
//!
//! A client draws the world at least `creeer_net::interp::MIN_DELAY` ticks in the past, between snapshots
//! (`creeer_net::interp`): a body is drawn from the first snapshot that has it to the last.
//! What comes reliably came at once: a felled part limbed was despawned as soon as the message
//! came, while its successor, spawned in the same tick, was drawn only once the past drawn
//! reached its first snapshot, so for 3 ticks neither was. The same held for a tree going over
//! (its stem cut at the stump before its trunk was drawn), a stone struck (taken from the
//! ground before its body was drawn) and anything laid at rest (laid while its body was still
//! drawn). Now each round's reliable messages follow a [`ServerMessage::Round`] naming the
//! snapshot they went with, and what changes the drawn world (a despawn, things laid or taken,
//! trees cut) is held until the snapshot whose bodies are drawn is that round's: the old and
//! the new change places within one frame. Unity's Netcode for Entities does the same for its
//! interpolated ghosts: a despawn waits until the interpolation tick reaches the tick it was
//! despawned at, and a spawn until it reaches the tick it came at (`GhostDespawnSystem`,
//! "Ghost spawning", Netcode for Entities manual).

use super::Connection;
use creeer_net::entity::EntityId;
use creeer_net::message::ServerMessage;
use std::collections::VecDeque;

/// The messages held, each with the round it went with.
#[derive(Debug, Default)]
pub(crate) struct Held {
    /// The round the reliable messages now coming went with (none before the first).
    round: Option<u32>,
    messages: VecDeque<(u32, ServerMessage)>,
}

impl Connection {
    /// The reliable messages after this went with the snapshot of network tick `tick`.
    pub(super) fn round(&mut self, tick: u32) {
        self.held.round = Some(tick);
    }

    /// `message` changes what is drawn: held until its round is drawn (at once before any
    /// round was told).
    pub(super) fn hold(&mut self, message: ServerMessage) {
        match self.held.round {
            Some(round) => self.held.messages.push_back((round, message)),
            None => self.apply(message),
        }
    }

    /// The held messages of the rounds drawn now, applied in the order they came.
    /// A despawn (and what is taken from where it lay: a stone struck vanished for two
    /// frames, 2026-12-23) waits one snapshot further than the rest: its round's
    /// replacement snapshot is only actually drawn by `Playback::sample`
    /// once `drawn_at` reaches the first received snapshot at or after the
    /// round — a newly spawned entity is absent until its first
    /// snapshot's tick, however far its span has begun — so removing the
    /// old entity at the span's beginning would leave neither drawn (the
    /// severance flash). In-place changes (cuts, laid, trees) are
    /// drawn from the span's beginning and keep it.
    pub(super) fn apply_drawn(&mut self) {
        let drawn = self.drawn_round();
        while self.held.messages.front().is_some_and(|m| m.0 <= drawn) {
            let blocking = matches!(
                self.held.messages.front().map(|m| &m.1),
                Some(ServerMessage::Despawn(_) | ServerMessage::Taken(_))
            ) && self.held.messages.front().is_some_and(|m| {
                let round = m.0;
                // The round's replacement snapshot: the first received
                // snapshot at or after the round (its own when it came),
                // else nothing is drawn from it yet at all.
                let boundary = self
                    .receiver
                    .snapshots()
                    .find(|s| s.tick >= round)
                    .map_or(u32::MAX, |s| s.tick);
                f64::from(boundary) > self.drawn_at
            });
            if blocking {
                break;
            }
            if let Some((_, message)) = self.held.messages.pop_front() {
                self.apply(message);
            }
        }
    }

    /// The round whose bodies are drawn now: the first snapshot after the tick drawn at (the
    /// newest, drawn run on past it; any, before the first snapshot).
    fn drawn_round(&self) -> u32 {
        let mut snapshots = self.receiver.snapshots().peekable();
        if snapshots.peek().is_none() {
            return u32::MAX;
        }
        let mut last = 0;
        for s in snapshots {
            last = s.tick;
            if f64::from(s.tick) > self.drawn_at {
                break;
            }
        }
        last
    }

    /// A despawn of `id` held, done now: it is spawned again as something else (a character
    /// fallen or up again), replacing what was drawn at once, as before. Held cuts for `id`
    /// belong to the replaced entity and are dropped.
    pub(super) fn despawn_now(&mut self, id: EntityId) {
        let held = std::mem::take(&mut self.held.messages);
        for (round, message) in held {
            match message {
                ServerMessage::Despawn(gone) if gone == id => self.apply(message),
                ServerMessage::SolidCut { entity, .. } if entity == id => {}
                ServerMessage::Marks(m) if m.entity == id || self.is_piece(m.entity, id) => {}
                other => self.held.messages.push_back((round, other)),
            }
        }
    }

    /// A tree's cut told: kept with the whole of its stem as it is now, each blow's cut made
    /// again as the server made it (ADR-0170).
    pub(crate) fn tree_cut(&mut self, mut told: creeer_net::message::TreeCut) {
        // (Of one that is down nothing is drawn with the tree: its stump is a body.)
        if told.solid.is_empty()
            && !told.down
            && let Some(had) = self.trees.get(&told.id)
        {
            told.solid.clone_from(&had.solid);
        }
        let cuts = std::mem::take(&mut told.cuts);
        if !cuts.is_empty()
            && let Some(mut stem) = super::receive::decode_solid(&told.solid)
        {
            for cut in cuts {
                // (Told in order and none lost, it is the server's own to the last bit.)
                if let Ok(cut) =
                    creeer_math::codec::Reader::new(&cut).get::<creeer_sim::solid::SolidCut>()
                {
                    stem.apply(cut);
                }
            }
            let mut w = creeer_math::codec::Writer::new();
            w.put(&stem.spec());
            told.solid = w.finish();
        }
        self.trees.insert(told.id, told);
    }

    /// What `message` changes, now.
    fn apply(&mut self, message: ServerMessage) {
        match message {
            ServerMessage::Despawn(id) => {
                self.aim_shapes.forget(id);
                if let Some(creeer_net::entity::Kind::Solid(old)) = self.kinds.get(&id) {
                    for piece in &old.pieces {
                        self.solids.remove(&creeer_net::entity::EntityId(piece.id));
                    }
                }
                self.solids.remove(&id);
                self.kinds.remove(&id);
                self.broken.remove(&id);
                self.ages.remove(&id);
                self.swings.remove(&id);
                self.swing_aims.remove(&id);
                self.captured_swings.remove(&id);
                self.items.remove(&id);
            }
            ServerMessage::Taken(ids) => {
                for id in &ids {
                    self.laid.remove(id);
                }
                self.taken.extend(ids);
            }
            ServerMessage::Laid(laid) => {
                for l in laid {
                    self.laid.insert(l.id, l);
                }
            }
            ServerMessage::Trees(cuts) => {
                for c in cuts {
                    self.tree_cut(c);
                }
            }
            ServerMessage::SolidCut {
                entity,
                revision,
                cut,
            } => self.solid_cut(entity, revision, &cut),
            ServerMessage::Marks(marks) => self.solid_marks(&marks),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "solid_sync_tests.rs"]
mod solid_sync_tests;
