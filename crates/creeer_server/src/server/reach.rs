//! What the players reach for and strike, judged as they saw it (G1.4d–e, `world/reach.rs`,
//! `world/strikes.rs`): a client counts the server's ticks as its snapshots are numbered, the
//! world its own (which go back when a save is loaded); and what they carry (G1.6a).

use super::Server;
use crate::session::Session;
use creeer_net::entity::EntityId;
use creeer_net::message::{Command, RefusalKind, ServerMessage, Target};

/// What runs out of a vessel is told of every so many ticks.
const STREAMS_EVERY: u64 = 3;
/// And what is in one looked at so often.
const VESSELS_EVERY: u64 = 9;

impl Server {
    /// The world's tick at server tick `net` (as snapshots are numbered; fractional).
    pub fn world_tick(&self, net: f64) -> f64 {
        #[allow(clippy::cast_precision_loss)] // ticks within 2⁵³
        let world = self.world.tick as f64;
        net - f64::from(self.net_tick) + world
    }

    /// Avatar `avatar`'s player's `command`, a strike's ticks turned to the world's.
    pub(super) fn command(&mut self, command: &Command, avatar: EntityId) -> Result<(), String> {
        let seen = |t: &Target| Target {
            seen: self.world_tick(t.seen),
            ..*t
        };
        let command = match command {
            Command::Strike { target, started } => Command::Strike {
                target: seen(target),
                started: self.world_tick(*started),
            },
            Command::Grab(t) => Command::Grab(seen(t)),
            Command::Stance { target, on } => Command::Stance {
                target: seen(target),
                on: *on,
            },
            Command::Stow(Some(t)) => Command::Stow(Some(seen(t))),
            Command::PutIn(t) => Command::PutIn(seen(t)),
            Command::TakeFrom { container, item } => Command::TakeFrom {
                container: seen(container),
                item: *item,
            },
            Command::Open(t) => Command::Open(seen(t)),
            Command::Unfasten(t) => Command::Unfasten(seen(t)),
            Command::SetPost(t) => Command::SetPost(seen(t)),
            Command::Fasten { target, fastener } => Command::Fasten {
                target: seen(target),
                fastener: fastener.clone(),
            },
            Command::StrikeLoose { loose, started } => Command::StrikeLoose {
                loose: *loose,
                started: self.world_tick(*started),
            },
            Command::StrikeTree {
                tree,
                target,
                look,
                started,
            } => Command::StrikeTree {
                tree: *tree,
                target: seen(target),
                look: *look,
                started: self.world_tick(*started),
            },
            other => other.clone(),
        };
        self.world.apply(&command, Some(avatar))
    }

    /// Client `id`'s player's `command` was refused, and why: told to them (G1.6), and
    /// noted. A refused strike carries its kind, judged by state not wording: inside a
    /// swing under way it is `StillSwinging` (that swing stands), else `StrikeStopped`.
    pub(super) fn refuse(
        &mut self,
        id: creeer_net::renet::ClientId,
        player: String,
        why: String,
        command: &Command,
        avatar: EntityId,
    ) {
        let strike = matches!(
            command,
            Command::Strike { .. } | Command::StrikeLoose { .. } | Command::StrikeTree { .. }
        );
        let kind = match strike {
            true if self.world.swing_active(avatar) => RefusalKind::StillSwinging,
            true => RefusalKind::StrikeStopped,
            false => RefusalKind::Other,
        };
        if let Some(s) = self.sessions.get_mut(&id) {
            s.queue(&ServerMessage::Refusal(why.clone(), kind));
        }
        self.events.push(super::Event::CommandRefused(player, why));
    }

    /// Tells each player whose inventory changed what they now carry (G1.6a).
    pub(super) fn tell_inventories(&mut self) {
        for (avatar, note) in self.world.take_notes() {
            let note = ServerMessage::Note(note);
            for s in self
                .sessions
                .values_mut()
                .filter(|s| s.avatar == Some(avatar))
            {
                s.queue(&note);
            }
        }
        for avatar in self.world.take_inventories() {
            let inventory = ServerMessage::Inventory(self.world.inventory(avatar));
            for s in self
                .sessions
                .values_mut()
                .filter(|s| s.avatar == Some(avatar))
            {
                s.queue(&inventory);
            }
        }
    }

    /// Tells each player whose bench stance changed what it now is (ADR 00XX):
    /// its measured surface, or none when left, refused or moved out of.
    pub(super) fn tell_stances(&mut self) {
        for (avatar, stance) in self.world.take_stances() {
            let message = ServerMessage::Stance(stance);
            for s in self
                .sessions
                .values_mut()
                .filter(|s| s.avatar == Some(avatar))
            {
                s.queue(&message);
            }
        }
    }

    /// Tells the sessions that see them of the swings started since, as of network ticks,
    /// and of the blows that fell (landed or missed): the server's contact result, so a
    /// blow is heard on what it actually struck and a miss as a miss.
    pub(super) fn tell_swings_and_blows(&mut self) {
        for report in self.world.take_reports() {
            let message = ServerMessage::Blow {
                who: report.by,
                on: report.on,
                at: report.at,
                missed: report.missed,
                member: report.member.clone(),
            };
            for session in self.sessions.values_mut().filter(|s| s.has(report.by)) {
                session.queue(&message);
            }
        }
        let sparks = self.world.take_sparks();
        let world = &self.world;
        for burst in sparks {
            let message = ServerMessage::Sparks(creeer_net::message::Burst {
                at: burst.at,
                normal: burst.normal,
                energy_j: burst.energy_j,
            });
            for session in self.sessions.values_mut().filter(|s| {
                burst.by.is_some_and(|by| s.has(by))
                    || s.avatar.and_then(|id| world.index(id)).is_some_and(|i| {
                        let p = world.world.bodies[i].structure.position[0];
                        let view = crate::session::VIEW;
                        p.distance_squared(burst.at) <= view * view
                    })
            }) {
                session.queue(&message);
            }
        }
        if self.world.tick.is_multiple_of(VESSELS_EVERY) {
            for id in self.world.vessels_changed() {
                let Some(look) = self.world.item_look(id) else {
                    continue;
                };
                let message = ServerMessage::Item(id, Box::new(look));
                for session in self.sessions.values_mut().filter(|s| s.has(id)) {
                    session.queue(&message);
                }
            }
        }
        let streams =
            (self.world.streams().iter()).filter(|_| self.world.tick.is_multiple_of(STREAMS_EVERY));
        for s in streams {
            let message = ServerMessage::Pouring(*s);
            let near = |session: &&mut Session| {
                let i = session.avatar.and_then(|id| self.world.index(id));
                i.is_some_and(|i| {
                    let p = self.world.world.bodies[i].structure.position[0];
                    p.distance(s.from) <= crate::session::VIEW
                })
            };
            for session in self.sessions.values_mut().filter(near) {
                session.queue(&message);
            }
        }
        for (id, started) in self.world.take_swings_started() {
            // (Begun a few ticks ahead, or a tick or two back.)
            let ahead = i64::try_from(started).unwrap_or(i64::MAX)
                - i64::try_from(self.world.tick).unwrap_or(i64::MAX);
            let at = i64::from(self.net_tick) + ahead;
            let Ok(at) = u32::try_from(at) else { continue };
            for session in self.sessions.values_mut().filter(|s| s.has(id)) {
                session.queue(&ServerMessage::Swing(id, at));
            }
        }
    }
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod items_tests;
