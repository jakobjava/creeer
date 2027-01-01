//! What the server tells a client as it plays: its welcome, what comes into and leaves its
//! view, the snapshots, and its own character's state only the server knows.

use super::Connection;
use creeer_math::codec::{Reader, Writer};
use creeer_math::glam::DVec3;
use creeer_net::entity::{EntityId, Kind, SolidEntity};
use creeer_net::interp::Pose;
use creeer_net::link::MemoryEnd;
use creeer_net::message::{Command, RefusalKind, ServerMessage, StruckMember};
use creeer_sim::solid::{SolidBody, SolidCut};
use renet_netcode::NetcodeClientTransport;
use std::collections::BTreeMap;

/// A stream is told of again sooner than this (s), or runs no more.
const STREAM_LASTS: f64 = 0.2;

/// Where the connection stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Connecting, or waiting for the server's welcome.
    Connecting,
    /// In the game.
    Joined,
    /// The server refused it (why).
    Refused(String),
    /// The connection is gone (why).
    Closed(String),
}

/// What the server said of the client when it joined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Welcome {
    /// The client's id.
    pub client: u64,
    /// Its avatar.
    pub avatar: EntityId,
    /// The planet's data file.
    pub planet: String,
}

pub(super) enum Link {
    Memory(MemoryEnd),
    Udp(Box<NetcodeClientTransport>),
}

/// A swing's blow as the server told it (landed or missed, on what, where): the contact
/// result a client's own prediction is corrected by.
#[derive(Clone, Debug, PartialEq)]
pub struct BlowReport {
    pub who: EntityId,
    /// What it landed on (none: the ground, a miss, or `member`).
    pub on: Option<EntityId>,
    /// Where it landed, or where it swung at (world, m).
    pub at: DVec3,
    /// Whether it landed on nothing.
    pub missed: bool,
    /// The member it landed on when that is no entity (a standing tree's stem).
    pub member: Option<StruckMember>,
}

/// A percussion spark burst replicated from a physical contact strike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SparkEvent {
    pub at: DVec3,
    pub normal: DVec3,
    pub energy_j: f64,
}

impl Connection {
    pub(super) fn handle(&mut self, message: ServerMessage) {
        self.bump_poses();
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
                // A kind change (a character fallen, what it holds changed) respawns it:
                // its swing under way — tick, locked aim, captured swing — stands across
                // the respawn; a wield change mid-swing does not retime or drop it.
                let swing = (
                    self.swings.remove(&id),
                    self.swing_aims.remove(&id),
                    self.captured_swings.remove(&id),
                );
                self.despawn_now(id);
                if let Some(at) = swing.0 {
                    self.swings.insert(id, at);
                }
                if let Some(a) = swing.1 {
                    self.swing_aims.insert(id, a);
                }
                if let Some(c) = swing.2 {
                    self.captured_swings.insert(id, c);
                }
                self.broken.remove(&id);
                self.items.remove(&id);
                self.aim_shapes.forget(id);
                // Seed the solid cache whole (rule e): later changes to
                // this solid arrive as `SolidCut` messages on top of it.
                // A compound's pieces seed under their solid ids beside the
                // root's; the previous kind's pieces are dropped first.
                if let Some(Kind::Solid(old)) = self.kinds.get(&id) {
                    for piece in &old.pieces {
                        self.solids.remove(&EntityId(piece.id));
                    }
                }
                match &kind {
                    Kind::Solid(sol) => {
                        match decode_solid(&sol.spec) {
                            Some(body) => {
                                self.solids.insert(id, body);
                            }
                            None => {
                                self.solids.remove(&id);
                            }
                        }
                        for piece in &sol.pieces {
                            match decode_solid(&piece.spec) {
                                Some(body) => {
                                    self.solids.insert(EntityId(piece.id), body);
                                }
                                None => {
                                    self.solids.remove(&EntityId(piece.id));
                                }
                            }
                        }
                    }
                    _ => {
                        self.solids.remove(&id);
                    }
                }
                self.kinds.insert(id, kind);
            }
            ServerMessage::Matter(id, now) => {
                if let Some(Kind::Body(_, was) | Kind::Solid(SolidEntity { matter: was, .. })) =
                    self.kinds.get_mut(&id)
                {
                    *was = now;
                }
            }
            ServerMessage::Round(tick) => self.round(tick),
            // What the world drawn in the past shows changes when its round is drawn (`held.rs`).
            m @ (ServerMessage::Despawn(_)
            | ServerMessage::Taken(_)
            | ServerMessage::Laid(_)
            | ServerMessage::Trees(_)
            | ServerMessage::SolidCut { .. }
            | ServerMessage::Marks(_)) => self.hold(m),
            ServerMessage::Age(id, age) => {
                self.ages.insert(id, age);
            }
            // (The player's own swing is its own, from when it asked.)
            ServerMessage::Swing(id, at) => {
                if self.welcome.as_ref().is_none_or(|w| w.avatar != id) {
                    self.swings.insert(id, at);
                    // Its swing captured as it began (what it held then), for its drawn clock.
                    if let Some(c) = self.capture_swing(id) {
                        self.captured_swings.insert(id, c);
                    }
                }
            }
            ServerMessage::Blow {
                who,
                on,
                at,
                missed,
                member,
            } => {
                self.blow_reports.push(BlowReport {
                    who,
                    on,
                    at,
                    missed,
                    member,
                });
                // Bounded: past 4096 the oldest half is dropped (counted, so a consumer
                // indexing by count resynchronises), never grown without end.
                if self.blow_reports.len() > 4096 {
                    let drop = self.blow_reports.len() / 2;
                    self.blow_reports.drain(..drop);
                    #[allow(clippy::cast_possible_truncation)] // half of 4096
                    let drop = drop as u64;
                    self.reports_dropped += drop;
                }
            }
            ServerMessage::Edits {
                first,
                log,
                in_place,
            } => self.edited(first, &log, in_place),
            ServerMessage::Plastic(id, plastic) => self.deformed(id, &plastic),
            ServerMessage::Snapshot(snapshot) => self.snapshot(&snapshot),
            ServerMessage::Machines(list) => self.machines = list,
            ServerMessage::Stance(stance) => {
                self.stance = stance;
                self.stance_seq = self.stance_seq.wrapping_add(1);
            }
            ServerMessage::Pouring(s) => {
                self.pouring.retain(|(p, _)| p.out_of != s.out_of);
                self.pouring.push((s, std::time::Instant::now()));
            }
            ServerMessage::Sparks(creeer_net::message::Burst {
                at,
                normal,
                energy_j,
            }) => {
                if energy_j.is_finite() && energy_j > 0.0 && at.is_finite() && normal.is_finite() {
                    self.spark_events.push(SparkEvent {
                        at,
                        normal,
                        energy_j,
                    });
                    if self.spark_events.len() > 512 {
                        self.spark_events.drain(..256);
                    }
                }
            }
            ServerMessage::Mech(mech) => {
                self.mech = mech;
                self.mech_at = Some(std::time::Instant::now());
            }
            ServerMessage::Profile(report) => self.profile = Some(report),
            ServerMessage::Inventory(inventory) => self.inventory = inventory,
            ServerMessage::Note(note) => self.noted = Some((note, std::time::Instant::now())),
            ServerMessage::Item(id, look) => {
                self.items.insert(id, *look);
            }
            ServerMessage::Refusal(why, kind) => {
                // A refused strike stops short through the body, on the refusal's KIND
                // (never its wording): the drawn swing the server refused is taken down
                // at once, its locked aim and captured swing with it — the arm comes back
                // from a raise that will never land. A `StillSwinging` refusal is for an
                // extra click inside a swing already drawn: that swing stands.
                if kind == RefusalKind::StrikeStopped
                    && let Some(avatar) = self.welcome.as_ref().map(|w| w.avatar)
                    && self.swinging(avatar).is_some()
                {
                    self.swings.remove(&avatar);
                    self.swing_aims.remove(&avatar);
                    self.captured_swings.remove(&avatar);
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

    /// Applies one solid change message (rule e): the same
    /// `SolidBody::apply_message` the server ran, then the same
    /// deterministic recentre its commit ran — so this client's cells are
    /// bit-identical to the server's, and `kinds` (what drawing/aim decode)
    /// is kept in step. A revision that does not follow (or an unreadable
    /// cut) drops the cache and asks for the whole shape instead.
    pub fn solid_cut(&mut self, id: EntityId, revision: u32, cut_bytes: &[u8]) {
        self.bump_poses();
        if !self.kinds.contains_key(&id) && !self.solids.contains_key(&id) {
            return;
        }
        // A compound piece's cut is never told incrementally (the server
        // re-tells its root's whole kind): ask for the root whole instead.
        if !self.kinds.contains_key(&id)
            && let Some((root, _)) = self.kinds.iter().find(|(_, kind)| {
                matches!(kind, Kind::Solid(sol) if sol.pieces.iter().any(|p| EntityId(p.id) == id))
            })
        {
            self.command(Command::WantSolid(*root));
            return;
        }
        let mut body = match self
            .solids
            .get(&id)
            .cloned()
            .or_else(|| match self.kinds.get(&id) {
                Some(Kind::Solid(sol)) => decode_solid(&sol.spec),
                _ => None,
            }) {
            Some(b) => b,
            None => {
                self.command(Command::WantSolid(id));
                return;
            }
        };
        let cut: SolidCut = match Reader::new(cut_bytes).get() {
            Ok(c) => c,
            Err(_) => {
                self.solids.remove(&id);
                self.command(Command::WantSolid(id));
                return;
            }
        };
        match body.apply_message(revision.wrapping_sub(1), cut) {
            Ok(_) => {
                body.recenter();
                let mut w = Writer::new();
                w.put(&body.spec());
                let bytes = w.finish();
                let rev = body.revision;
                if let Some(Kind::Solid(sol)) = self.kinds.get_mut(&id) {
                    sol.spec = bytes;
                    sol.revision = rev;
                }
                self.solids.insert(id, body);
            }
            Err(_) => {
                self.solids.remove(&id);
                self.command(Command::WantSolid(id));
            }
        }
    }

    /// Blow reports dropped as the bounded prefix (so a consumer indexing by count can
    /// resynchronise its index by this much).
    pub fn reports_dropped(&self) -> u64 {
        self.reports_dropped
    }

    /// What runs out of vessels in view now: told of a moment ago.
    pub fn streams(&self) -> impl Iterator<Item = &creeer_net::message::Pouring> {
        (self.pouring.iter())
            .filter(|(_, told)| told.elapsed().as_secs_f64() < STREAM_LASTS)
            .map(|(s, _)| s)
    }

    /// Drains percussion spark bursts received since the last call.
    pub fn drain_sparks(&mut self) -> Vec<SparkEvent> {
        std::mem::take(&mut self.spark_events)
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

/// A solid's whole-shape bytes as a body (the spawn/resync path).
pub(super) fn decode_solid(bytes: &[u8]) -> Option<SolidBody> {
    let spec: creeer_sim::solid::codec::SolidSpec = Reader::new(bytes).get().ok()?;
    Some(SolidBody::from_spec(spec))
}
