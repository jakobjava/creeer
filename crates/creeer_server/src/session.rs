//! A client's session: who it is, its avatar and inputs, what it has been told, and what it
//! is sent each round within its budget.
//!
//! Every send round the session works out its view (what lies within [`VIEW`] of its avatar;
//! what it has stays until beyond [`VIEW`] · [`LEAVE`], so nothing at the edge comes and goes
//! every round), queues what came into view (spawns), what left it (despawns), the terrain
//! edits it has not had and the shape changes of what it has; the pacer lets out of that
//! queue what the budget pays for (`creeer_net::channel`), and the snapshot takes the rest of
//! the budget: the states of what the client has been told of, most important first.

use crate::replicate::{Shapes, state};
use crate::session_mech::{MechSend, mech_send};
use crate::world::ServerWorld;
use creeer_math::glam::DVec3;
use creeer_net::channel::{Pacer, RELIABLE, UNRELIABLE};
use creeer_net::entity::EntityId;
use creeer_net::interest::{Grid, importance};
use creeer_net::message::{Age, Plastic, ServerMessage, to_bytes};
use creeer_net::predict::{InputQueue, NEARBY};
use creeer_net::renet::{ClientId, RenetServer};
use creeer_net::snapshot::Sender;
use creeer_terrain::edits::Edits;
use std::collections::{HashSet, VecDeque};

pub use crate::session_mech::{COMMAND_BURST, COMMANDS_PER_SECOND, EDITS_PER_MESSAGE, LEAVE, VIEW};

/// A message waiting to be sent, and the entity it brings into view if it is a spawn.
#[derive(Debug)]
pub(crate) struct Queued {
    pub(crate) bytes: Vec<u8>,
    pub(crate) spawns: Option<EntityId>,
    /// The body it tells a change of (a cut, new marks): told whole, that has them.
    pub(crate) changes: Option<EntityId>,
}

/// One client's session.
#[derive(Debug, Default)]
pub struct Session {
    /// The connection.
    pub client: ClientId,
    /// The player, once they said who they are.
    pub player: Option<String>,
    /// Their avatar, once they have one.
    pub avatar: Option<EntityId>,
    /// Their inputs as they come.
    pub inputs: InputQueue,
    sender: Sender,
    pacer: Pacer,
    pub(crate) outbox: VecDeque<Queued>,
    /// What the client has been sent the spawn of.
    spawned: HashSet<EntityId>,
    /// What it will be, once the queue lets the spawn out.
    pending: HashSet<EntityId>,
    /// Spawned entities whose kind changed (fresh Spawn replaces in place).
    refresh: HashSet<EntityId>,
    edits_told: usize,
    /// Replacement sequence told: replaced edits resent, each once.
    replaced_told: u64,
    /// How many of the loose things picked up it has been told (G1.6c).
    taken_told: usize,
    /// How much of the log of items laid on the ground it has been told (G1.6).
    laid_told: usize,
    /// How much of the log of trees changed it has been told (G1.7).
    trees_told: usize,
    /// Last mechanical revision sent to this client (G3.1).
    mech_rev: u64,
    allowance: crate::session_mech::Allowance,
}

/// A joint's side, or a load in someone's hands: not predicted on its own.
pub(crate) fn joined(world: &ServerWorld, id: EntityId, i: usize) -> bool {
    world.in_hands(id)
        || (world.world.joints().iter()).any(|j| j.a.0 == i || j.b.is_some_and(|b| b.0 == i))
}

impl Session {
    /// A session for connection `client`.
    pub fn new(client: ClientId) -> Self {
        Self {
            client,
            ..Self::default()
        }
    }

    /// It is in the server's own process: what it is sent goes over no wire.
    pub fn is_local(&mut self) {
        self.pacer = Pacer::local();
    }

    /// The newest snapshot the client says it has.
    pub fn acknowledged(&mut self, tick: u32) {
        self.sender.ack(tick);
    }

    /// Whether it may give `command` now (and counts it).
    pub fn may_command(&mut self, command: &creeer_net::message::Command) -> bool {
        self.allowance.take(command)
    }

    /// Queues a reliable message.
    pub fn queue(&mut self, message: &ServerMessage) {
        self.outbox.push_back(Queued {
            bytes: to_bytes(message),
            spawns: None,
            changes: None,
        });
    }

    /// The world was replaced: what was queued of the old one goes, what the client has of
    /// it is despawned, and its edits are sent again from the first (which replace its own).
    pub fn restart(&mut self) {
        self.outbox.clear();
        self.pending.clear();
        self.refresh.clear();
        let mut gone: Vec<EntityId> = self.spawned.drain().collect();
        gone.sort_unstable();
        for id in gone {
            self.queue(&ServerMessage::Despawn(id));
        }
        self.edits_told = 0;
        self.replaced_told = 0;
        self.taken_told = 0;
        self.laid_told = 0;
        self.trees_told = 0;
        self.inputs = InputQueue::default();
    }
    /// Entity `id` became something else (a character fallen, a compound cut): keep it
    /// in `spawned`/`pending` and queue an in-place kind refresh on the next view update.
    pub fn forget(&mut self, id: EntityId) {
        if self.has(id) {
            self.refresh.insert(id);
        }
    }

    /// Whether the client has (or is about to have) entity `id`.
    pub fn has(&self, id: EntityId) -> bool {
        self.spawned.contains(&id) || self.pending.contains(&id)
    }

    /// Every entity the client has (or is about to have): for dropping
    /// derived caches of solids no client holds (rule d).
    pub fn held_ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.spawned
            .iter()
            .copied()
            .chain(self.pending.iter().copied())
    }

    /// Where the client looks from: its avatar, or where avatars appear.
    fn centre(&self, world: &ServerWorld) -> DVec3 {
        self.avatar
            .and_then(|id| world.index(id))
            .map_or(world.spawn(), |i| {
                world.world.bodies[i].structure.position[0]
            })
    }

    /// Queues what came into and left the client's view, and the edits it has not had.
    pub fn update_view(
        &mut self,
        world: &ServerWorld,
        grid: &Grid,
        shapes: &mut Shapes,
        tick: u32,
    ) {
        let centre = self.centre(world);
        // One search for both: what may stay, and of that what is near enough to come (standing stems never spawn: GS-9).
        let around = grid.around(centre, VIEW * LEAVE);
        let near: HashSet<EntityId> = around
            .iter()
            .filter(|(id, p)| {
                (*p - centre).length_squared() <= VIEW * VIEW && !world.told_with_tree(*id)
            })
            .map(|e| e.0)
            .collect();
        let kept: HashSet<EntityId> = around.into_iter().map(|e| e.0).collect();
        // Left: gone from the world, or beyond the view.
        let gone: Vec<EntityId> = self
            .spawned
            .iter()
            .chain(&self.pending)
            .filter(|id| !kept.contains(id))
            .copied()
            .collect();
        for id in gone {
            self.refresh.remove(&id);
            self.outbox.retain(|q| q.spawns != Some(id));
            if !self.pending.remove(&id) {
                self.spawned.remove(&id);
                self.queue(&ServerMessage::Despawn(id));
            }
        }
        // Came (new in view, or already spawned and needing a fresh kind): oldest id first.
        let mut came: Vec<EntityId> = near.into_iter().filter(|id| !self.has(*id)).collect();
        came.extend(
            self.refresh
                .drain()
                .filter(|id| kept.contains(id) && !world.told_with_tree(*id)),
        );
        came.sort_unstable();
        came.dedup();
        for id in came {
            let Some(i) = world.index(id) else { continue };
            let joined = joined(world, id, i);
            let drawn = world.drawn(i);
            let kind = shapes.kind(id, &world.world.bodies[i], (&drawn, joined), world.tick);
            let mut msgs = vec![Queued {
                bytes: to_bytes(&ServerMessage::Spawn(id, kind)),
                spawns: Some(id),
                changes: None,
            }];
            // What an item is, and a made thing's pieces, right after it (G1.6).
            if let Some(look) = world.item_look(id) {
                msgs.push(Queued {
                    bytes: to_bytes(&ServerMessage::Item(id, Box::new(look))),
                    spawns: Some(id),
                    changes: None,
                });
            }
            // Its age right after it (G1.3c); unsent with it if it leaves first.
            if let Some(age) = world.age_told(id, tick) {
                msgs.push(Queued {
                    bytes: to_bytes(&ServerMessage::Age(id, age)),
                    spawns: Some(id),
                    changes: None,
                });
            }
            // (It has every cut and mark on it so far. Sent after it, each cut from before was one
            // it did not follow: the piece was thrown away and asked for again, 40 times over, as
            // one sawed; 2026-12-26.)
            self.outbox.retain(|q| q.changes != Some(id));
            // Replace any earlier unsent spawn for `id` in place so FIFO order with
            // later messages (e.g. `Trees(down)` or `Laid`) is preserved and bursts coalesce.
            if let Some(pos) = self.outbox.iter().position(|q| q.spawns == Some(id)) {
                self.outbox.retain(|q| q.spawns != Some(id));
                for (k, msg) in msgs.into_iter().enumerate() {
                    self.outbox.insert(pos + k, msg);
                }
            } else {
                self.outbox.extend(msgs);
            }
            if !self.spawned.contains(&id) {
                self.pending.insert(id);
            }
        }
        // Edits not yet had (all of the world's: the terrain is everyone's).
        let edits = world.terrain.edits();
        let log = edits.log();
        // Edits replaced in their place since (a dig spot grown) that it had: each again, alone
        // (sent again from the first, every blow sent a quarry's whole log after its hole).
        let replaced = edits.replaced_since(self.replaced_told, self.edits_told);
        self.replaced_told = edits.replacement_seq();
        for k in replaced {
            let mut part = Edits::default();
            part.push(log[k]);
            self.queue(&ServerMessage::Edits {
                first: k as u64,
                log: part.to_bytes(),
                in_place: true,
            });
        }
        while self.edits_told < log.len() {
            let to = (self.edits_told + EDITS_PER_MESSAGE).min(log.len());
            let mut part = Edits::default();
            for edit in &log[self.edits_told..to] {
                part.push(*edit);
            }
            let first = self.edits_told as u64;
            self.edits_told = to;
            self.queue(&ServerMessage::Edits {
                first,
                log: part.to_bytes(),
                in_place: false,
            });
        }
        // What was laid on the ground, then what was picked up (everyone's, as the terrain is;
        // in that order, so what was laid and taken at once is gone).
        let (laid, told) = world.laid_since(self.laid_told);
        self.laid_told = told;
        if !laid.is_empty() {
            self.queue(&ServerMessage::Laid(laid));
        }
        let taken = world.taken_since(self.taken_told);
        if !taken.is_empty() {
            self.taken_told += taken.len();
            self.queue(&ServerMessage::Taken(taken.to_vec()));
        }
        // Trees cut into or felled (everyone's).
        let (trees, told) = world.trees_since(self.trees_told);
        self.trees_told = told;
        if !trees.is_empty() {
            self.queue(&ServerMessage::Trees(trees));
        }
    }

    /// Queues a structure's shape change, if the client has it.
    pub fn plastic(&mut self, id: EntityId, change: &Plastic) {
        if self.has(id) {
            self.queue(&ServerMessage::Plastic(id, change.clone()));
        }
    }

    /// Queues an entity's changed age (G1.3c), if the client has it.
    pub fn age(&mut self, id: EntityId, age: Age) {
        if self.has(id) {
            self.queue(&ServerMessage::Age(id, age));
        }
    }

    /// Sends its own character as only the server knows it (G1.2): its jetpack's gas, its
    /// health, whether it is down. A few bytes a round.
    pub fn own(&self, renet: &mut RenetServer, world: &ServerWorld) {
        let Some(avatar) = self.avatar.filter(|a| world.index(*a).is_some()) else {
            return;
        };
        let person = world.person(avatar);
        let own = to_bytes(&ServerMessage::Own {
            gas: world.gas(avatar),
            health: person.map_or(1.0, |p| p.health),
            hurt: person.map_or([0.0; 4], |p| p.hurt),
            fallen: person.is_some_and(crate::world::people::Person::fallen),
            load: world.load(avatar),
        });
        renet.send_message(self.client, UNRELIABLE, own);
    }

    /// Sends what the budget pays for this round (`seconds` since the last), then the
    /// snapshot of (network) tick `tick`.
    pub fn send(&mut self, renet: &mut RenetServer, world: &ServerWorld, seconds: f64, tick: u32) {
        self.pacer.refill(seconds);
        self.allowance.refill(seconds);
        // The round's messages go with this tick's snapshot: said first, once (5 bytes).
        let mut round = Some(to_bytes(&ServerMessage::Round(tick)));
        while let Some(q) = self.outbox.front() {
            let marker = round.as_ref().map_or(0, Vec::len);
            if !self.pacer.may_send(q.bytes.len() + marker) {
                break;
            }
            if let Some(marker) = round.take() {
                self.pacer.send(marker.len());
                renet.send_message(self.client, RELIABLE, marker);
            }
            let q = self.outbox.pop_front().expect("a front");
            self.pacer.send(q.bytes.len());
            if let Some(id) = q.spawns {
                self.pending.remove(&id);
                self.spawned.insert(id);
            }
            renet.send_message(self.client, RELIABLE, q.bytes);
        }
        let centre = self.centre(world);
        let mut view: Vec<_> = self
            .spawned
            .iter()
            .filter_map(|id| {
                let body = &world.world.bodies[world.index(*id)?];
                let s = &body.structure;
                let distance = (s.position[0] - centre).length();
                Some((
                    *id,
                    state(body),
                    importance(distance, s.velocity[0].length()),
                ))
            })
            .collect();
        view.sort_by_key(|v| v.0);
        // Less the message's tag (saturating: while a large reliable head is waiting the
        // budget may yield to 1 byte, leaving 0 for snapshot entries that round).
        let budget = self.pacer.snapshot_budget().saturating_sub(1);
        // The bodies the client may predict, near its avatar (`predict::NEARBY`).
        let near: Vec<_> = (view.iter())
            .filter(|(id, ..)| {
                let at = world
                    .index(*id)
                    .map(|i| world.world.bodies[i].structure.position[0]);
                at.is_some_and(|p| (p - centre).length() < NEARBY)
            })
            .map(|v| v.0)
            .collect();
        let snapshot = (self.sender).write(tick, self.inputs.last(), &view, (budget, &near));
        let message = to_bytes(&ServerMessage::Snapshot(snapshot));
        self.pacer.snapshot(message.len());
        self.pacer.flush();
        renet.send_message(self.client, UNRELIABLE, message);
        let rev = world.mech_revision();
        match mech_send(world.mech_active(), self.mech_rev, rev) {
            MechSend::Skip => {}
            MechSend::Unreliable => {
                self.mech_rev = rev;
                let mech = to_bytes(&ServerMessage::Mech(world.mech_view()));
                renet.send_message(self.client, UNRELIABLE, mech);
            }
            MechSend::Reliable => {
                self.mech_rev = rev;
                let mech = to_bytes(&ServerMessage::Mech(world.mech_view()));
                renet.send_message(self.client, RELIABLE, mech);
            }
        }
    }
}
