//! The planet sandbox as a client of a server (F5, ADR-0008): of one it hosts itself for a
//! singleplayer game (on a thread of its own, joined by an in-process connection), or of a
//! dedicated server over UDP (`--connect`). Either way the window only draws what it is
//! told and asks for what the player does; the world is the server's.

use crate::physics_sandbox::PhysicsSnapshot;
use creeer_math::glam::DVec3;
use creeer_net::channel::TICK_RATE;
use creeer_net::message::Command;
use creeer_server::client::Status;
use creeer_server::host::{Host, read_save, write_save};
use creeer_server::world::load_terrain;
use creeer_server::{Connection, Server, ServerWorld};
use creeer_terrain::Terrain;
use creeer_terrain::edits::{Edit, Edits};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The planet a singleplayer game is on.
pub const PLANET: &str = "planets/home.ron";
/// The player's name in a singleplayer game.
const PLAYER: &str = "player";

/// The drawn snapshot built for one frame stamp (m14): the stamp it was built
/// at (`Connection::poses_stamp` plus the counts a snapshot reads) and its
/// vectors, kept so the next stamp refills the same allocations (clear +
/// refill) and a second ask in the stamp does not rebuild at all.
struct SnapshotCache {
    stamp: u64,
    snap: PhysicsSnapshot,
}

/// A game: the connection, and the server if this process hosts it.
pub struct PlanetSession {
    /// The connection to the server.
    pub connection: Connection,
    host: Option<Host>,
    /// Client time not yet ticked (s).
    behind: f64,
    disconnected: Option<String>,
    hosted_creative: bool,
    snapshot_cache: std::cell::RefCell<Option<SnapshotCache>>,
    /// Snapshots actually built (tests and benches).
    snapshot_builds: std::cell::Cell<u64>,
}

impl std::fmt::Debug for PlanetSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanetSession")
            .field("connection", &self.connection)
            .field("hosted", &self.host.is_some())
            .finish_non_exhaustive()
    }
}

impl PlanetSession {
    /// A singleplayer game on the reference planet (`creative`: sandbox tools, jetpack, kit).
    ///
    /// # Errors
    /// If the planet cannot be loaded.
    pub fn singleplayer(creative: bool) -> Result<(Self, Arc<Terrain>), String> {
        let data = crate::content::data();
        let mut world = ServerWorld::new(Arc::clone(&data), load_terrain(&data, PLANET)?, PLANET);
        world.creative = creative;
        Self::hosting(world)
    }

    /// A singleplayer game of `world` on the reference planet.
    ///
    /// # Errors
    /// If the planet cannot be loaded.
    pub fn hosting(world: ServerWorld) -> Result<(Self, Arc<Terrain>), String> {
        let (data, creative) = (Arc::clone(&world.data), world.creative);
        let mut server = Server::new(world);
        let end = server.connect_memory();
        let mut connection = Connection::memory(end, PLAYER, data.hash());
        let terrain = load_terrain(&data, PLANET)?;
        connection.attach_terrain(Arc::clone(&terrain), &data);
        let host = Some(Host::spawn(server));
        Ok((
            Self {
                connection,
                host,
                behind: 0.0,
                disconnected: None,
                hosted_creative: creative,
                snapshot_cache: std::cell::RefCell::new(None),
                snapshot_builds: std::cell::Cell::new(0),
            },
            terrain,
        ))
    }

    /// A game on the dedicated server at `server`, as `name`: waits (up to ten seconds) to
    /// be welcomed, then loads the planet it names. Returns it with the client's terrain.
    ///
    /// # Errors
    /// If the server cannot be reached, refuses, or names a planet this client lacks.
    pub fn connect(server: SocketAddr, name: &str) -> Result<(Self, Arc<Terrain>), String> {
        let data = crate::content::data();
        let mut connection = Connection::udp(server, name, data.hash())?;
        let start = Instant::now();
        let step = Duration::from_millis(10);
        loop {
            connection.update(step);
            connection.flush();
            match connection.status() {
                Status::Joined => break,
                Status::Refused(why) => return Err(format!("refused: {why}")),
                Status::Closed(why) => return Err(format!("could not connect: {why}")),
                Status::Connecting if start.elapsed() > Duration::from_secs(10) => {
                    return Err(format!("no answer from {server}"));
                }
                Status::Connecting => std::thread::sleep(step),
            }
        }
        let planet = connection
            .welcome
            .as_ref()
            .map(|w| w.planet.clone())
            .unwrap_or_default();
        let terrain = load_terrain(&data, &planet)?;
        connection.attach_terrain(Arc::clone(&terrain), &data);
        let session = Self {
            connection,
            host: None,
            behind: 0.0,
            disconnected: None,
            hosted_creative: false,
            snapshot_cache: std::cell::RefCell::new(None),
            snapshot_builds: std::cell::Cell::new(0),
        };
        Ok((session, terrain))
    }

    /// Whether this process hosts the game (it may save and load it).
    pub fn hosted(&self) -> bool {
        self.host.is_some()
    }
    pub fn disconnected(&self) -> Option<&str> {
        self.disconnected.as_deref()
    }
    pub fn inspection_available(&self) -> bool {
        self.hosted_creative
    }
    fn note_disconnect(&mut self) -> bool {
        if self.disconnected.is_none()
            && let Status::Closed(why) | Status::Refused(why) = self.connection.status()
        {
            self.disconnected = Some(why.clone());
        }
        self.disconnected.is_some()
    }
    pub fn update(&mut self, dt: f64, (walk, jump, thrust): (DVec3, bool, DVec3)) {
        if self.note_disconnect() {
            return;
        }
        let (to_each, after, mut behind) = frame_ticks(self.behind, dt);
        let started = Instant::now();
        let mut deferred = false;
        for (k, to) in to_each.iter().enumerate() {
            if k > 0 && started.elapsed() > Duration::from_millis(33) {
                behind = deferred_behind(&to_each, k, after);
                deferred = true;
                break;
            }
            self.connection.update(Duration::from_secs_f64(*to));
            if self.note_disconnect() {
                break;
            }
            self.connection.input(walk, jump, thrust);
            self.connection.flush();
        }
        if !deferred && self.disconnected.is_none() {
            self.connection.update(Duration::from_secs_f64(after));
        }
        self.behind = behind;
    }
    pub fn command(&mut self, command: Command) {
        if !self.note_disconnect() {
            self.connection.command(command);
        }
    }

    /// Asks for a terrain edit.
    pub fn edit(&mut self, edit: Edit) {
        let mut one = Edits::default();
        one.push(edit);
        self.command(Command::Edit(one.to_bytes()));
    }

    /// Saves the world to `path` (hosted games only).
    /// # Errors
    /// If this process does not host the game, or the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let host = self.host.as_ref().ok_or("only the host saves the world")?;
        write_save(path, &host.save()?).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Loads the world from `path`, a save of any version (hosted games only).
    /// # Errors
    /// If this process does not host the game, or the file is no save of this planet.
    pub fn load(&self, path: &Path) -> Result<(), String> {
        let host = self.host.as_ref().ok_or("only the host loads a world")?;
        host.load(read_save(path)?)
    }

    /// The server's tick times, if this process hosts it.
    pub fn tick_times(&self) -> Option<(creeer_core::TimingStats, u64)> {
        self.host.as_ref().map(|h| (h.tick_times(), h.tick()))
    }

    /// What a creative server this process hosts shows of its built structures (ADR-0039).
    pub fn inspection(&self, shares: bool) -> Option<creeer_server::world::site::Inspection> {
        self.host.as_ref().and_then(|h| h.inspection(shares))
    }
}

#[path = "planet_net_snapshot.rs"]
mod snapshot_build;

fn frame_ticks(behind: f64, dt: f64) -> (Vec<f64>, f64, f64) {
    let tick = 1.0 / f64::from(TICK_RATE);
    let mut left = dt.clamp(0.0, 0.25);
    let mut behind = behind.clamp(0.0, 0.25);
    let mut to_each = Vec::new();
    // Owed ticks first, at full length (round 1/item 2: a deferred tick runs
    // its real duration, never zero); then the partial-tick loop as before.
    while behind >= tick {
        to_each.push(tick);
        behind -= tick;
    }
    behind = if behind < 1e-12 { 0.0 } else { behind };
    while behind + left >= tick - 1e-12 {
        let to = (tick - behind).clamp(0.0, left);
        to_each.push(to);
        left -= to;
        behind = (behind + to - tick).max(0.0);
    }
    (to_each, left, behind + left)
}
fn deferred_behind(to_each: &[f64], executed: usize, after: f64) -> f64 {
    (to_each[executed..].iter().sum::<f64>() + after).min(0.25)
}
#[cfg(test)]
#[path = "planet_net_tests.rs"]
mod frame_tests;
#[cfg(test)]
#[path = "poses_frame_tests.rs"]
mod poses_frame_tests;
