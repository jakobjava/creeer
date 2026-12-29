//! What a client is told of a solid it has as it changes: its cuts, and what is drawn on it.

use crate::session::{Queued, Session};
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
