//! What a client is told of a solid it has as it changes: its cuts, and what is drawn on it.

use crate::replicate::matter_of;
use crate::session::{Queued, Session, joined};
use crate::world::ServerWorld;
use creeer_net::entity::EntityId;
use creeer_net::message::{Marks, ServerMessage, to_bytes};

impl Session {
    /// Queues one solid change message (rule e), if the client has the
    /// solid: (entity, revision after the cut, encoded `SolidCut`).
    pub fn solid_cut(&mut self, id: EntityId, revision: u32, cut: Vec<u8>) {
        if self.has(id) {
            self.outbox.push_back(Queued {
                bytes: to_bytes(&ServerMessage::SolidCut {
                    entity: id,
                    revision,
                    cut,
                }),
                spawns: None,
                changes: Some(id),
            });
        }
    }

    /// Queues what `id` is made of now, its shape as told before, if the client has it (else, and
    /// where that says too little, it is told whole). Told whole each time it was taken or let go
    /// of, a carved cog held back all after it for half a second, that the player had it now
    /// among that, and the hands did with it as they liked till then (2026-12-31, ADR-0167).
    pub fn matter(&mut self, id: EntityId, world: &ServerWorld) {
        let Some(i) = world.index(id).filter(|_| self.has(id)) else {
            return;
        };
        let (body, joined) = (&world.world.bodies[i], joined(world, id, i));
        match matter_of(body, &world.drawn(i), joined) {
            Some(matter) => self.outbox.push_back(Queued {
                bytes: to_bytes(&ServerMessage::Matter(id, matter)),
                spawns: None,
                changes: Some(id),
            }),
            None => self.forget(id),
        }
    }

    /// Queues what is new of the lines on a solid of the body `root`, if the client has that.
    /// (Told whole again before it is sent, the solid has them: `Session::update_view`.)
    pub fn marks(&mut self, root: EntityId, marks: &Marks) {
        if self.has(root) {
            self.outbox.push_back(Queued {
                bytes: to_bytes(&ServerMessage::Marks(marks.clone())),
                spawns: None,
                changes: Some(root),
            });
        }
    }
}

#[cfg(test)]
#[path = "session_solids_tests.rs"]
mod tests;
