//! What the server tells a client as it plays: its welcome, what comes into and leaves its
//! view, the snapshots, and its own character's state only the server knows.

use super::{Connection, Status, Welcome};
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use creeer_net::message::ServerMessage;
use std::collections::BTreeMap;

/// A swing's blow as the server told it (landed or missed, on what, where): the contact
/// result a client's own prediction is corrected by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlowReport {
    pub who: EntityId,
    /// What it landed on (none: the ground, or a miss).
    pub on: Option<EntityId>,
    /// Where it landed, or where it swung at (world, m).
    pub at: DVec3,
    /// Whether it landed on nothing.
    pub missed: bool,
}

impl Connection {
    pub(super) fn handle(&mut self, message: ServerMessage) {
        match message {
            ServerMessage::Welcome {
                client,
                avatar,
                planet,
                ..
            } => {
                self.status = Status::Joined;
                self.welcome = Some(Welcome {
                    client,
                    avatar,
                    planet,
                });
            }
            ServerMessage::Refused(why) => self.status = Status::Refused(why),
            ServerMessage::Spawn(id, kind) => {
                self.despawn_now(id);
                self.broken.remove(&id);
                self.aim_shapes.forget(id);
                self.kinds.insert(id, kind);
            }
            ServerMessage::Round(tick) => self.round(tick),
            // What the world drawn in the past shows changes when its round is drawn (`held.rs`).
            m @ (ServerMessage::Despawn(_)
            | ServerMessage::Taken(_)
            | ServerMessage::Laid(_)
            | ServerMessage::Trees(_)) => self.hold(m),
            ServerMessage::Age(id, age) => {
                self.ages.insert(id, age);
            }
            // (The player's own swing is its own, from when it asked.)
            ServerMessage::Swing(id, at) => {
                if self.welcome.as_ref().is_none_or(|w| w.avatar != id) {
                    self.swings.insert(id, at);
                }
            }
            ServerMessage::Blow {
                who,
                on,
                at,
                missed,
            } => {
                self.blow_reports.push(BlowReport {
                    who,
                    on,
                    at,
                    missed,
                });
            }
            ServerMessage::Edits {
                first,
                log,
                in_place,
            } => self.edited(first, &log, in_place),
            ServerMessage::Plastic(id, plastic) => self.deformed(id, &plastic),
            ServerMessage::Snapshot(snapshot) => self.snapshot(&snapshot),
            ServerMessage::Machines(list) => self.machines = list,
            ServerMessage::Mech(mech) => {
                self.mech = mech;
                self.mech_at = Some(std::time::Instant::now());
            }
            ServerMessage::Profile(report) => self.profile = Some(report),
            ServerMessage::Inventory(inventory) => self.inventory = inventory,
            ServerMessage::Note(note) => self.noted = Some((note, std::time::Instant::now())),
            ServerMessage::Item(id, look) => {
                self.items.insert(id, look);
            }
            ServerMessage::Refusal(why) => {
                // A refused strike stops short through the body: the drawn swing the
                // server refused (out of reach as it judged it, nothing in hand, not on
                // the body as seen) is taken down at once, its locked aim with it — the
                // arm comes back from a raise that will never land, instead of swinging
                // through at air. A "still swinging" refusal is for an extra click inside
                // a swing already drawn: that swing stands.
                let own = self.welcome.as_ref().map(|w| w.avatar);
                let strike_refusal = why.contains("reach")
                    || why.contains("on the body")
                    || why.contains("in hand to strike")
                    || why.contains("no tree stands")
                    || why.contains("not on its stem")
                    || why == "down";
                if strike_refusal
                    && let Some(avatar) = own
                    && self.swinging(avatar).is_some()
                {
                    self.swings.remove(&avatar);
                    self.swing_aims.remove(&avatar);
                }
                self.refused = Some((why, std::time::Instant::now()));
            }
            ServerMessage::Own {
                gas,
                health,
                hurt,
                fallen,
                load,
            } => {
                (self.gas, self.health, self.fallen) = (gas, health, fallen);
                self.hurt = hurt;
                if let Some(p) = &mut self.predicted {
                    p.set_gas(gas);
                    p.set_load(load);
                    p.set_fallen(fallen);
                }
            }
        }
    }

    pub(super) fn snapshot(&mut self, bytes: &[u8]) {
        let mut drawn = None;
        self.ingest_snapshot(bytes, &mut drawn);
        if let Some(drawn) = drawn {
            self.reconcile_newest(&drawn);
        }
    }

    /// Decodes a queued snapshot into `self.receiver`, capturing the pre-batch drawn poses once
    /// so `Connection::update` reconciles only the newest snapshot after draining the queue
    /// (preventing exponential replay spirals when multiple snapshots arrive after a frame stall).
    pub(super) fn ingest_snapshot(
        &mut self,
        bytes: &[u8],
        drawn: &mut Option<BTreeMap<EntityId, Pose>>,
    ) {
        if drawn.is_none() {
            *drawn = Some(self.playback.sample(&self.receiver));
        }
        let _ = self.receiver.read(bytes);
    }

    pub(super) fn reconcile_newest(&mut self, drawn: &BTreeMap<EntityId, Pose>) {
        if let (Some(w), Some(p), Some(snapshot)) =
            (&self.welcome, &mut self.predicted, self.receiver.newest())
        {
            let at = |id| drawn.get(&id).map(|pose| pose.position);
            p.reconcile(snapshot, (w.avatar, &self.kinds), at);
        }
    }
}
