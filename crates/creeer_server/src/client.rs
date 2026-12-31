//! The client's side of the game's protocol: its connection to a server (in process or over UDP)
//! and everything that told it: who it is, what it sees and how that moves (drawn a little in the
//! past, between snapshots), the terrain's edits, and its own avatar (predicted).

use crate::play::record::Act;
use crate::predicted::Predicted;
use creeer_math::glam::DVec3;
use creeer_net::channel::{RELIABLE, TICK_RATE, UNRELIABLE, config};
use creeer_net::entity::{EntityId, Kind};
use creeer_net::interp::Playback;
use creeer_net::link::MemoryEnd;
use creeer_net::message::{ClientMessage, Command, ServerMessage, from_bytes, to_bytes};
use creeer_net::predict::INPUT_EVERY;
use creeer_net::renet::RenetClient;
use creeer_net::snapshot::Receiver;
use creeer_terrain::Terrain;
use creeer_terrain::edits::Edits;
use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

/// A connection to a server.
pub struct Connection {
    renet: RenetClient,
    link: Link,
    name: String,
    /// The hash of its data packs, sent in its hello.
    content: u64,
    said_hello: bool,
    status: Status,
    pub welcome: Option<Welcome>,
    /// What each entity in view is.
    pub kinds: BTreeMap<EntityId, Kind>,
    /// Editable solids held here (seeded whole, advanced by `SolidCut`).
    pub solids: BTreeMap<EntityId, creeer_sim::solid::SolidBody>,
    /// Each entity's age, as the server last told it (G1.3c).
    pub ages: BTreeMap<EntityId, creeer_net::message::Age>,
    /// This player's bench stance as last told (ADR 00XX), and how many times told.
    pub stance: Option<creeer_net::message::StanceView>,
    pub stance_seq: u64,
    /// When each character last began a swing (G1.4e: the network tick).
    pub swings: BTreeMap<EntityId, u32>,
    /// The player's own last swing's locked aim (point and body as aimed when it began).
    pub swing_aims: BTreeMap<EntityId, Aimed>,
    /// Each swing's captured swing, drawn/sounded on its own clock (never retimed mid-swing).
    pub captured_swings: BTreeMap<EntityId, CapturedSwing>,
    /// Blow reports in order (sounds consume by index; prefix dropped past 4096, counted below).
    pub blow_reports: Vec<BlowReport>,
    reports_dropped: u64,
    /// Percussion spark bursts received since the client last drained them.
    pub spark_events: Vec<SparkEvent>,
    pouring: Vec<(creeer_net::message::Pouring, std::time::Instant)>, // running out of vessels
    /// The members of structures that are broken.
    pub broken: BTreeMap<EntityId, BTreeSet<u32>>,
    /// The world's machines as the server last told them (F7.4).
    pub machines: Vec<creeer_net::message::MachineView>,
    /// Mounted mechanical primitives and belts (G3.1, ADR-0045).
    pub mech: creeer_net::message::MechNetState,
    /// When `mech` was last updated locally (for smooth client-side angle extrapolation).
    pub mech_at: Option<std::time::Instant>,
    /// The server's profile, as its last report gave it (while asked for: `watch_profile`).
    pub profile: Option<creeer_net::message::ProfileReport>,
    /// The jetpack's gas, as the server last told it (kg).
    pub gas: f64,
    /// Its health (a share), and whether it is down, as the server last told them.
    pub health: f64,
    pub fallen: bool,
    /// What each of the body's parts has taken (head, torso, arms, legs; G1.9).
    pub hurt: [f64; 4],
    /// What the player carries (G1.6a), and loose things taken from the ground (G1.6c).
    pub inventory: creeer_net::message::Inventory,
    pub taken: BTreeSet<u64>,
    /// The items laid at rest on the ground, by id (G1.6: drawn, not bodies).
    pub laid: BTreeMap<u64, creeer_net::message::Laid>,
    /// Standing trees cut into or felled, by id (G1.7).
    pub trees: BTreeMap<u64, creeer_net::message::TreeCut>,
    /// Why the last command was refused, and when it was told (G1.6).
    pub refused: Option<(String, std::time::Instant)>,
    /// What came of the last thing done, and when it was told (G1.6).
    pub noted: Option<(String, std::time::Instant)>,
    /// What item bodies are (G1.6), by entity: a word, and a made thing's pieces.
    pub items: BTreeMap<EntityId, creeer_net::message::ItemLook>,
    /// The terrain's edits, as the server has them.
    pub edits: Edits,
    /// Changes whenever edits were replaced rather than added to.
    pub edits_generation: u64,
    /// Edits added/replaced/dropped since the views last took them: where terrain is drawn anew.
    pub edits_dirty: Vec<creeer_terrain::edits::Edit>,
    receiver: Receiver,
    playback: Playback,
    drawn_at: f64,
    /// The shapes aimed at, built once each (`aim.rs`).
    aim_shapes: aim::AimShapes,
    /// The drawn poses sampled this frame (`draw.rs`): one sample per variant until the frame moves on.
    poses_state: draw::PosesState,
    /// What changes the drawn world, held until its round is drawn; the own load as steered.
    held: held::Held,
    steered: steered::Steered,
    terrain: Option<Arc<Terrain>>,
    pub(crate) predicted: Option<Predicted>,
    /// Where the eyes are drawn, stooping (first person; G2.11 A4): placing aims from there.
    pub eyes: Option<DVec3>,
    /// The way the own trunk faces as drawn, level: what is carried goes with it (ADR-0128).
    /// None where no body is drawn: with the view then.
    pub trunk: Option<DVec3>,
    /// What the hands hold is held at a vice (`in_vice.rs`).
    pub at_vice: bool,
    /// Whether this tick is a send round (every [`INPUT_EVERY`]).
    due: bool,
    /// What it sent, act by act, while recording (`record`), and the commands since the last input.
    recording: Option<(Vec<Act>, Vec<Command>)>,
}
impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("status", &self.status)
            .field("entities", &self.kinds.len())
            .finish_non_exhaustive()
    }
}
impl Connection {
    fn with(renet: RenetClient, link: Link, name: &str, content: u64) -> Self {
        Self {
            renet,
            link,
            name: name.to_owned(),
            content,
            said_hello: false,
            status: Status::Connecting,
            welcome: None,
            kinds: BTreeMap::new(),
            solids: BTreeMap::new(),
            broken: BTreeMap::new(),
            ages: BTreeMap::new(),
            stance: None,
            stance_seq: 0,
            swings: BTreeMap::new(),
            swing_aims: BTreeMap::new(),
            captured_swings: BTreeMap::new(),
            blow_reports: Vec::new(),
            reports_dropped: 0,
            spark_events: Vec::new(),
            pouring: Vec::new(),
            machines: Vec::new(),
            mech: creeer_net::message::MechNetState::default(),
            mech_at: None,
            profile: None,
            gas: creeer_sim::character::TANK,
            health: 1.0,
            hurt: [0.0; 4],
            fallen: false,
            inventory: creeer_net::message::Inventory::default(),
            taken: BTreeSet::new(),
            laid: BTreeMap::new(),
            trees: BTreeMap::new(),
            refused: None,
            noted: None,
            items: BTreeMap::new(),
            edits: Edits::default(),
            edits_generation: 0,
            edits_dirty: Vec::new(),
            receiver: Receiver::default(),
            playback: Playback::new(1.0 / f64::from(TICK_RATE)),
            drawn_at: 0.0,
            aim_shapes: aim::AimShapes::default(),
            poses_state: draw::PosesState::default(),
            held: held::Held::default(),
            steered: steered::Steered::default(),
            terrain: None,
            predicted: None,
            eyes: None,
            trunk: None,
            at_vice: false,
            due: true,
            recording: None,
        }
    }

    /// Records from now on every input and command it sends (`play::record`).
    pub fn record(&mut self) {
        self.recording = Some((Vec::new(), Vec::new()));
    }

    /// What it recorded since `record` (and goes on recording).
    pub fn take_recording(&mut self) -> Vec<Act> {
        self.recording
            .as_mut()
            .map(|(acts, _)| std::mem::take(acts))
            .unwrap_or_default()
    }

    /// Joins as `name` (data of hash `content`) through `end` (`Server::connect_memory`).
    pub fn memory(end: MemoryEnd, name: &str, content: u64) -> Self {
        let mut renet = RenetClient::new(config());
        renet.set_connected();
        Self::with(renet, Link::Memory(end), name, content)
    }

    /// Joins as `name` the server at `server` over UDP.
    /// # Errors: if no socket can be opened.
    pub fn udp(server: SocketAddr, name: &str, content: u64) -> Result<Self, String> {
        let (renet, transport) = creeer_net::udp::connect(server, creeer_net::udp::fresh_id())
            .map_err(|e| e.to_string())?;
        Ok(Self::with(
            renet,
            Link::Udp(Box::new(transport)),
            name,
            content,
        ))
    }

    /// Where it stands.
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Gives it the terrain of the planet it plays on: edits applied, avatar predicted on it.
    pub fn attach_terrain(&mut self, terrain: Arc<Terrain>, data: &creeer_data::Data) {
        terrain.set_edits(self.edits.clone());
        // The planet's air and sea, as the server's world has them (its packs are this one's).
        let around = creeer_materials::species::SpeciesTable::from_data(data)
            .ok()
            .and_then(|species| {
                creeer_sim::surroundings::Surroundings::of(terrain.planet(), &species).ok()
            });
        self.predicted = Some(Predicted::new(Arc::clone(&terrain), around, data));
        self.terrain = Some(terrain);
    }

    /// `dt` passed: takes in what the server sent.
    pub fn update(&mut self, dt: Duration) {
        self.bump_poses();
        self.renet.update(dt);
        match &mut self.link {
            Link::Memory(end) => {
                for packet in end.receive() {
                    self.renet.process_packet(&packet);
                }
                if end.is_closed() {
                    self.renet.disconnect_due_to_transport();
                }
            }
            Link::Udp(transport) => {
                if let Err(e) = transport.update(dt, &mut self.renet) {
                    self.close(format!("network: {e}"));
                }
            }
        }
        if self.renet.is_disconnected() {
            let why = self
                .renet
                .disconnect_reason()
                .map_or("disconnected".into(), |r| r.to_string());
            self.close(why);
        }
        if self.renet.is_connected() && !self.said_hello {
            self.said_hello = true;
            let hello = ClientMessage::Hello {
                protocol: creeer_net::PROTOCOL_VERSION,
                name: self.name.clone(),
                content: self.content,
            };
            self.renet.send_message(RELIABLE, to_bytes(&hello));
        }
        while let Some(bytes) = self.renet.receive_message(RELIABLE) {
            if let Ok(message) = from_bytes::<ServerMessage>(&bytes) {
                self.handle(message);
            }
        }
        let mut got_snapshot = None;
        while let Some(bytes) = self.renet.receive_message(UNRELIABLE) {
            // (Its own character's state comes this way too, with every round.)
            if let Ok(m) = from_bytes::<ServerMessage>(&bytes) {
                match m {
                    ServerMessage::Snapshot(snapshot) => {
                        self.ingest_snapshot(&snapshot, &mut got_snapshot)
                    }
                    ServerMessage::Own { .. } | ServerMessage::Mech(_) => self.handle(m),
                    _ => {}
                }
            }
        }
        if let Some(drawn) = got_snapshot {
            self.reconcile_newest(&drawn);
        }
        self.playback.knows(self.steered_known());
        let played = self
            .playback
            .advance(dt.as_secs_f64() * f64::from(TICK_RATE), &self.receiver);
        // Before the oldest snapshot that one is drawn as it is: its tick is what is seen.
        let oldest = self.receiver.snapshots().next().map(|s| f64::from(s.tick));
        self.drawn_at = oldest.map_or(played, |t| played.max(t));
        self.apply_drawn();
        self.steered_advance();
        if let Some(p) = &mut self.predicted {
            p.advance(dt.as_secs_f64());
        }
    }

    fn close(&mut self, why: String) {
        if !matches!(self.status, Status::Refused(_) | Status::Closed(_)) {
            self.status = Status::Closed(why);
        }
    }

    /// One client tick of input: walk (m/s), jump, jetpack `thrust`; moves the predicted avatar.
    pub fn input(&mut self, walk: DVec3, jump: bool, thrust: DVec3) {
        self.bump_poses();
        let Some(p) = &mut self.predicted else { return };
        let input = p.input(walk, jump, thrust);
        if let Some((acts, commands)) = &mut self.recording {
            acts.push(Act {
                walk,
                jump,
                thrust,
                hold: input.hold,
                commands: std::mem::take(commands),
            });
        }
        let inputs = (input.seq % INPUT_EVERY == 0).then(|| p.to_send());
        self.steered_input(&input);
        let Some(inputs) = inputs else { return };
        self.due = true;
        let message = ClientMessage::Inputs {
            ack: self.receiver.newest().map_or(0, |s| s.tick),
            inputs,
        };
        self.renet.send_message(UNRELIABLE, to_bytes(&message));
    }

    /// Asks the world for something.
    pub fn command(&mut self, command: Command) {
        if matches!(command, Command::Grab(_)) {
            self.steered.reached = Some(self.drawn_at);
        }
        if let Some((_, commands)) = &mut self.recording {
            commands.push(command.clone());
        }
        self.renet
            .send_message(RELIABLE, to_bytes(&ClientMessage::Command(command)));
        self.due = true;
    }

    /// Asks the server for its profile, a report a second (`on`), or for no more.
    pub fn watch_profile(&mut self, on: bool) {
        self.renet
            .send_message(RELIABLE, to_bytes(&ClientMessage::Profile(on)));
        if !on {
            self.profile = None;
        }
        self.due = true;
    }

    /// Sends what it has to send, in a send round (or until it plays: at once).
    pub fn flush(&mut self) {
        if self.status == Status::Joined && self.predicted.is_some() && !self.due {
            return;
        }
        self.due = false;
        match &mut self.link {
            Link::Memory(end) => {
                if !end.send(self.renet.get_packets_to_send()) {
                    self.close("the server is gone".into());
                }
            }
            Link::Udp(transport) => {
                if let Err(e) = transport.send_packets(&mut self.renet) {
                    self.close(format!("network: {e}"));
                }
            }
        }
    }
}

mod aim;
pub use aim::{Aimed, CapturedSwing};
pub use place::{HOLD_ORIGIN_DROP, MIN_HOLD_DIST};
use receive::Link;
pub use receive::{BlowReport, SparkEvent, Status, Welcome};
mod apply;
pub mod bridge_bench;
mod draw;
mod grabbed;
mod held;
mod hold;
mod in_vice;
mod laying;
mod marks;
mod on_shaft;
mod place;
mod receive;
mod spot;
pub use {in_vice::InVice, laying::Laying, on_shaft::OnShaft, spot::Rests};
mod steered;
mod tipped;
#[cfg(test)]
pub(crate) use tipped::tipped;
#[cfg(test)]
mod told_tests;
