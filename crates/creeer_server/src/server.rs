//! The server: the world, the sessions of connected clients, their connections.
//! A tick takes in what clients sent, steers avatars, steps the world, and
//! every [`SEND_EVERY`] ticks sends each client what its view/budget call for.

use crate::replicate::Shapes;
use crate::session::Session;
use crate::world::{DT, ServerWorld};
use creeer_core::profile;
use creeer_net::PROTOCOL_VERSION;
use creeer_net::channel::{RELIABLE, SEND_EVERY, TICK_RATE, UNRELIABLE, config};
use creeer_net::interest::Grid;
use creeer_net::link::{MemoryEnd, memory};
use creeer_net::message::{ClientMessage, ServerMessage, from_bytes, to_bytes};
use creeer_net::renet::{ClientId, RenetServer, ServerEvent};
use renet_netcode::NetcodeServerTransport;
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

mod inbox;

/// The longest name a player may have (characters).
pub const LONGEST_NAME: usize = 32;
/// Ticks between the machines' list sent to every client (F7.4).
pub const MACHINES_EVERY: u32 = 60;
const CLOSE_AFTER: u64 = 30; // ticks a refused client hears why before disconnect

/// What happened that the host may want to show (joins, leaves, refusals).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Joined(String),
    Left(String),
    Refused(ClientId, String),
    CommandRefused(String, String),
}

/// The server.
pub struct Server {
    /// The world.
    pub world: ServerWorld,
    renet: RenetServer,
    sessions: BTreeMap<ClientId, Session>,
    shapes: Shapes,
    memory: Vec<(ClientId, MemoryEnd)>,
    udp: Option<NetcodeServerTransport>,
    closing: Vec<(ClientId, u64)>,
    events: Vec<Event>,
    next_memory: ClientId,
    /// Which of them are a singleplayer game's own.
    local: std::collections::BTreeSet<ClientId>,
    /// Ticks since the server started: what snapshots are numbered by (the world's own
    /// tick goes back when a save is loaded; a connection's must not).
    net_tick: u32,
    profiling: crate::profiling::Profiling,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("tick", &self.world.tick)
            .field("sessions", &self.sessions.len())
            .finish_non_exhaustive()
    }
}

impl Server {
    /// A server for `world`, with no one connected.
    pub fn new(world: ServerWorld) -> Self {
        Self {
            world,
            renet: RenetServer::new(config()),
            sessions: BTreeMap::new(),
            shapes: Shapes::default(),
            memory: Vec::new(),
            udp: None,
            closing: Vec::new(),
            events: Vec::new(),
            next_memory: 1,
            local: std::collections::BTreeSet::new(),
            net_tick: 0,
            profiling: crate::profiling::Profiling::default(),
        }
    }

    /// A singleplayer game's connection, as [`Server::connect_memory`] and sent to without the
    /// budget of a wire (ADR-0170).
    pub fn connect_local(&mut self) -> MemoryEnd {
        let id = self.next_memory_id();
        self.local.insert(id);
        self.connect_memory()
    }

    /// The next connection in process has this id: in the top 2³² (a UDP client picking one by
    /// chance: one in 2³²), in order.
    fn next_memory_id(&self) -> ClientId {
        (u64::MAX - u64::from(u32::MAX)) + self.next_memory
    }

    /// A connection in process, held to the budget of one over a wire: the client's end of it.
    pub fn connect_memory(&mut self) -> MemoryEnd {
        let id = self.next_memory_id();
        self.next_memory += 1;
        let (server_end, client_end) = memory();
        self.renet.add_connection(id);
        self.memory.push((id, server_end));
        client_end
    }

    /// Listens for clients over UDP at `addr` (port 0: any free one); returns where.
    ///
    /// # Errors
    /// If the socket cannot be bound.
    pub fn listen(&mut self, addr: SocketAddr) -> std::io::Result<SocketAddr> {
        let (_, transport) = creeer_net::udp::listen(addr)?;
        let at = transport.addresses()[0];
        self.udp = Some(transport);
        Ok(at)
    }

    /// What happened since the last call.
    pub fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// The players in the game.
    pub fn players(&self) -> Vec<&str> {
        self.sessions
            .values()
            .filter_map(|s| s.player.as_deref())
            .collect()
    }

    /// One tick.
    pub fn tick(&mut self) {
        let scope = profile::scope("server tick");
        let network = profile::scope("network in");
        let dt = Duration::from_secs_f64(DT);
        self.renet.update(dt);
        if let Some(udp) = &mut self.udp
            && let Err(e) = udp.update(dt, &mut self.renet)
        {
            self.events.push(Event::Refused(0, format!("network: {e}")));
        }
        for (id, end) in &self.memory {
            for packet in end.receive() {
                // A connection it no longer has: nothing to hand it to.
                let _ = self.renet.process_packet_from(&packet, *id);
            }
        }
        self.connections();
        self.receive();
        drop(network);
        let mut steered = std::collections::HashSet::new();
        for session in self.sessions.values_mut() {
            if let Some(avatar) = session.avatar {
                let input = session.inputs.take();
                self.world.steer(avatar, &input);
                steered.insert(avatar);
            }
        }
        // Avatars whose players left stand still (the last push would carry them on).
        for id in self.world.avatars() {
            if !steered.contains(&id) {
                self.world
                    .steer(id, &creeer_net::message::AvatarInput::default());
            }
        }
        let centres: Vec<_> = (self.sessions.values())
            .filter_map(|s| s.avatar.and_then(|id| self.world.index(id)))
            .map(|i| self.world.world.bodies[i].structure.position[0])
            .collect();
        self.world.regions(&centres);
        self.world.step();
        self.net_tick += 1;
        let sending = profile::scope("network out");
        if self.net_tick.is_multiple_of(MACHINES_EVERY) {
            let views = ServerMessage::Machines(self.world.machine_views());
            for session in self.sessions.values_mut().filter(|s| s.player.is_some()) {
                session.queue(&views);
            }
        }
        if self.net_tick.is_multiple_of(SEND_EVERY) {
            self.send();
        }
        let tick = self.world.tick;
        let (close, keep): (Vec<_>, Vec<_>) = self
            .closing
            .drain(..)
            .partition(|c| tick >= c.1 + CLOSE_AFTER);
        self.closing = keep;
        for (id, _) in close {
            self.renet.disconnect(id);
        }
        drop(sending);
        drop(scope);
        for (client, report) in self.profiling.end_tick(u64::from(self.net_tick)) {
            if let Some(session) = self.sessions.get_mut(&client) {
                session.queue(&report);
            }
        }
        // In process, the server is the transport: it sends, and removes the connections it
        // disconnected or whose client is gone.
        let renet = &mut self.renet;
        let ended = renet.disconnections_id();
        self.memory.retain(|(id, end)| {
            let packets = renet.get_packets_to_send(*id).unwrap_or_default();
            let open = end.send(packets) && !end.is_closed() && !ended.contains(id);
            if !open {
                renet.remove_connection(*id);
            }
            open
        });
        if let Some(udp) = &mut self.udp {
            udp.send_packets(&mut self.renet);
        }
    }

    /// Tells every player the world anew, after it was replaced: their avatar in it, and
    /// everything in it.
    pub(crate) fn restart_sessions(&mut self) {
        self.shapes = Shapes::default();
        let tick = self.net_tick;
        for session in self.sessions.values_mut() {
            session.restart();
            let Some(player) = session.player.clone() else {
                continue;
            };
            let avatar = self.world.avatar_of(&player);
            session.avatar = Some(avatar);
            session.queue(&ServerMessage::Welcome {
                client: session.client,
                avatar,
                tick,
                rate: TICK_RATE,
                planet: self.world.planet.clone(),
            });
        }
    }

    fn send(&mut self) {
        self.tell_swings_and_blows();
        self.tell_inventories();
        self.tell_stances();
        let changed = self.world.take_changed();
        self.world.tell_glows();
        let in_other_hands = self.world.take_in_other_hands();
        let aged = self.world.take_aged();
        let cut_notes = self.world.take_cut_notes();
        let marked = self.world.take_marked();
        let near: std::collections::HashSet<creeer_net::entity::EntityId> =
            self.sessions.values().flat_map(|s| s.held_ids()).collect();
        self.world.drop_far_solid_caches(&near); // rule d: far caches drop
        let world = &self.world;
        let at = world
            .ids()
            .iter()
            .zip(&world.world.bodies)
            .map(|(id, b)| (*id, b.structure.position[0]));
        let grid = Grid::new(at);
        let bodies = world.ids().iter().copied().zip(&world.world.bodies);
        let changes = self.shapes.changes(bodies, world.tick);
        let seconds = f64::from(SEND_EVERY) * DT;
        for session in self.sessions.values_mut().filter(|s| s.player.is_some()) {
            for id in &changed {
                session.forget(*id);
            }
            // A structure's change before its pieces (G2.11 Q: else drawn whole beside them).
            for (id, change) in &changes {
                session.plastic(*id, change);
            }
            for (id, revision, cut) in &cut_notes {
                // rule e, commit order
                session.solid_cut(*id, *revision, cut.clone());
            }
            for (root, marks) in &marked {
                session.marks(*root, marks);
            }
            for id in &in_other_hands {
                session.matter(*id, world);
            }
            session.update_view(world, &grid, &mut self.shapes, self.net_tick);
            for (id, _) in &aged {
                if let Some(age) = world.age_told(*id, self.net_tick) {
                    session.age(*id, age);
                }
            }
            session.send(&mut self.renet, world, seconds, self.net_tick);
            session.own(&mut self.renet, world);
        }
    }
}

#[cfg(test)]
mod people_tests;
#[cfg(test)]
mod play_tests;
mod reach;
#[cfg(test)]
mod reach_tests;
#[cfg(test)]
pub(crate) mod tests;

/// Why a client with data `content` may not join a server with `data`: the server's packs.
fn different_data(data: &creeer_data::Data, content: u64) -> String {
    let packs: Vec<String> = data
        .packs()
        .iter()
        .map(|p| format!("{} {}", p.name(), p.manifest.version))
        .collect();
    format!(
        "this server's data differs from yours (its packs: {}; content {:016x}, yours {content:016x})",
        packs.join(", "),
        data.hash()
    )
}
