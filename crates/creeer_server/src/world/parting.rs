//! What was held and let go while still inside its carrier's body: the two collide again once
//! they are apart (ADR-0147).
//!
//! A held thing passes its carrier's body (`carry.rs`), and laid down on a bench one leans over,
//! a handle ends up inside that body's box. Colliding again at once, the saw was thrown out of
//! it at 11 m/s, and the bench under it flew to pieces.
//!
//! So does a tool at the side, and what that is led round (ADR-0149).

use super::ServerWorld;
use creeer_net::entity::EntityId;

/// How near a thing is let pass a tool led round it (m): no nearer than it comes in a step, running.
const LED: f64 = 0.06;

impl ServerWorld {
    /// A tool hanging at somebody's side, body `load`, is led round what they pass: it goes by what
    /// it would knock against, until it is clear of that. (The hand that swings with it draws it back
    /// and turns it, as nobody notices doing. Held out there at the hand's full strength the frame
    /// of a saw hooked in under a bench dragged that 65 cm along; 2026-12-26.)
    pub(super) fn leads_round(&mut self, load: usize) {
        for touch in self.world.touching(load, LED) {
            let Some((k, _)) = touch.other else { continue };
            // (Whose hand it is it passes anyway, for as long as it is held.)
            if self.players[k].is_none() {
                self.world.let_pass(load, k);
                self.parting.insert((self.ids[load], self.ids[k]));
            }
        }
    }

    /// Bodies `a` and `b`, let pass each other till now, collide again: at once if they are
    /// apart, else as soon as they are.
    pub(super) fn part(&mut self, (a, b): (EntityId, EntityId)) {
        let (Some(i), Some(j)) = (self.index(a), self.index(b)) else {
            return;
        };
        if self.world.touches_body(j, i, 0.0) {
            self.world.let_pass(i, j);
            self.parting.insert((a, b));
        } else {
            self.world.let_collide(i, j);
            self.parting.remove(&(a, b));
        }
    }

    /// Those that have come apart since collide again; those taken in hand again stay as the
    /// hands have them.
    pub(super) fn parted(&mut self) {
        let pairs: Vec<_> = self.parting.iter().copied().collect();
        for (a, b) in pairs {
            let held = self.carrying.get(&a).is_some_and(|c| c.load == b);
            if held || self.index(a).is_none() || self.index(b).is_none() {
                self.parting.remove(&(a, b));
            } else {
                self.part((a, b));
            }
        }
    }
}

#[cfg(test)]
#[path = "parting_tests.rs"]
mod tests;
