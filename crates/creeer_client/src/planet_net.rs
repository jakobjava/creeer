//! The planet sandbox as a client of a server (F5, ADR-0008): of one it hosts itself for a
//! singleplayer game (on a thread of its own, joined by an in-process connection), or of a
//! dedicated server over UDP (`--connect`). Either way the window only draws what it is
//! told and asks for what the player does; the world is the server's.

use crate::animate::Body;
use crate::people::DrawnPerson;
use crate::physics_sandbox::{Look, PhysicsSnapshot};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::channel::TICK_RATE;
use creeer_net::entity::{EntityId, Kind, Shape};
use creeer_net::message::Command;
use creeer_server::client::Status;
use creeer_server::host::{Host, read_save, write_save};
use creeer_server::world::load_terrain;
use creeer_server::{Connection, Server, ServerWorld};
use creeer_sim::character::bones;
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

/// A game: the connection, and the server if this process hosts it.
pub struct PlanetSession {
    /// The connection to the server.
    pub connection: Connection,
    host: Option<Host>,
    /// Client time not yet ticked (s).
    behind: f64,
    disconnected: Option<String>,
    hosted_creative: bool,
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
    /// Client ticks due in `dt` (s): catch-up defers past the cap (m1); a gone
    /// connection steps nothing and sends no Inputs (M1).
    pub fn update(&mut self, dt: f64, (walk, jump, thrust): (DVec3, bool, DVec3)) {
        if self.note_disconnect() {
            return;
        }
        let (to_each, after, mut behind) = frame_ticks(self.behind, dt);
        let started = Instant::now();
        let mut deferred = false;
        for (k, to) in to_each.iter().enumerate() {
            if k > 0 && started.elapsed() > Duration::from_millis(33) {
                behind = deferred_behind(to_each, k, after);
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

    /// Asks the world for something (nothing, once the connection is gone).
    pub fn command(&mut self, command: Command) {
        let _ = self.disconnected.is_none().then(|| self.connection.command(command));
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

    /// What there is to draw: every entity in view where it is drawn now.
    pub fn snapshot(&self) -> PhysicsSnapshot {
        let c = &self.connection;
        let mut out = PhysicsSnapshot::default();
        let poses = c.poses();
        // The made tools in hands, drawn in them, not as bodies (G1.10).
        let in_hand: std::collections::BTreeSet<EntityId> = (c.kinds.values())
            .filter_map(|k| match k {
                Kind::Character { carries, .. } => carries.map(|c| c.load),
                _ => None,
            })
            .filter(|t| c.items.get(t).is_some_and(|l| l.grip.is_some()))
            .collect();
        for (id, kind) in &c.kinds {
            let Some(pose) = poses.get(id) else { continue };
            let (p, q) = (pose.position, pose.orientation);
            match kind {
                Kind::Body(Shape::Box(half), matter) => {
                    // Its age as of the moment drawn (G1.3c).
                    let age = c.ages.get(id).map_or((0.0, 0.0), |a| {
                        let exposure = a.exposure_at(c.drawn_at(), TICK_RATE);
                        #[allow(clippy::cast_possible_truncation)] // years and a share
                        let drawn = (exposure as f32, a.wear as f32);
                        drawn
                    });
                    // An item (G2.11): a block of its material, as what it is (`part_view.rs`).
                    if let Some(colour) = matter.colour {
                        out.things.push(crate::part_view::block(
                            id.0,
                            (p, q),
                            *half,
                            colour,
                            (age, matter.mass),
                        ));
                        continue;
                    }
                    out.boxes.push((p, q, *half));
                    out.box_look.push(Look::Crate);
                    out.box_age.push(age);
                }
                // An item (a cobble, G2.11) as a stone in its rock's colour; else the sandbox's ball.
                Kind::Body(Shape::Sphere(radius), matter) => match matter.colour {
                    Some(colour) => out.things.push(crate::part_view::Thing {
                        form: crate::part_view::Form::Lump(DVec3::splat(*radius)),
                        ..crate::part_view::block(
                            id.0,
                            (p, q),
                            DVec3::ZERO,
                            colour,
                            ((0.0, 0.0), 0.0),
                        )
                    }),
                    None => out.spheres.push((p, *radius)),
                },
                // A character (G1.3e): standing, its body's frame; fallen, its segments'.
                Kind::Character {
                    look,
                    fallen,
                    carries,
                    ..
                } => {
                    let body = if *fallen {
                        fallen_bones(*id, (p, q), c).map(Body::Fallen)
                    } else {
                        Some(Body::Standing(p, q))
                    };
                    // A made tool in hand (G1.10), drawn there, not as its body.
                    let made = (carries.and_then(|t| c.items.get(&t.load)))
                        .and_then(|l| Some((l.parts.clone(), l.grip?)));
                    if let Some(body) = body {
                        let look = look.clone();
                        // Its drawn swing aims at its locked target's elevation.
                        let swing_pitch = c.swing_aims.get(id).map(|a| {
                            let up = q * DVec3::Y;
                            let to = a.point - creeer_sim::reach::shoulders(p, up);
                            creeer_math::det::atan2(to.dot(up), to.reject_from(up).length())
                        });
                        out.people.push(DrawnPerson {
                            key: id.0,
                            look,
                            body,
                            swing: c.swinging(*id),
                            captured: c.captured_swing(*id),
                            swing_pitch,
                            holding: (carries.filter(|_| made.is_none())) // G2.10
                                .and_then(|h| crate::held_load::load(&h, &c.kinds, &poses)),
                            made,
                        });
                    }
                }
                // Drawn with its person.
                Kind::Segment { .. } => {}
                // An item's hull (a stone, a rod, a made thing's pieces: G1.6c, G2.11) as what it
                // is (`part_view.rs`); a colourless one, a broken structure's lone piece, fitted
                // as its member's piece (`part_fit.rs`).
                Kind::Body(Shape::Hull(corners), matter) => {
                    if in_hand.contains(id) {
                        continue;
                    }
                    let parts = c.items.get(id).map_or(&[][..], |l| l.parts.as_slice());
                    let at = (p, q);
                    if !parts.is_empty() || matter.colour.is_some() {
                        let colour = matter.colour.unwrap_or([128, 120, 110]);
                        crate::part_view::item(&mut out.things, at, corners, colour, parts, id.0);
                    } else {
                        out.things.extend(crate::part_fit::piece(id.0, at, corners));
                    }
                }
                // Drawn by `tree_view.rs` and `solid_view.rs`.
                Kind::Tree(_) | Kind::Solid(_) => {}
                Kind::Structure(frame) => {
                    let broken = c.broken.get(id);
                    // Built by hand (it has fastened joints, radius 0, or rectangular timber
                    // sections): its members as wood (`part_view::Made::Built`, G2.11), coalesced
                    // along straight runs so subdivided planks look continuous (`member_runs.rs`);
                    // else (a steel frame) as tubes.
                    let built =
                        frame.radii.contains(&0.0) || frame.boxes.iter().any(Option::is_some);
                    #[allow(clippy::cast_possible_truncation)] // fewer than 4 billion
                    let is_broken = |k: usize| broken.is_some_and(|set| set.contains(&(k as u32)));
                    if built {
                        crate::member_runs::emit(&mut out.things, id.0, frame, (p, q), is_broken);
                    }
                    for (k, [a, b]) in frame.members.iter().enumerate() {
                        let (Some(na), Some(nb)) =
                            (frame.nodes.get(*a as usize), frame.nodes.get(*b as usize))
                        else {
                            continue;
                        };
                        let gone = is_broken(k);
                        // Each member at its own radius; fastened joints are not drawn (G2.3).
                        let radius = frame.radii.get(k).copied().unwrap_or(frame.radius);
                        if radius > 0.0 && (!built || gone) {
                            let ends = (p + q * *na, p + q * *nb);
                            out.beams.push((ends.0, ends.1, radius, 0.0, gone));
                        }
                    }
                }
            }
        }
        let asleep = c
            .receiver()
            .newest()
            .map_or(0, |s| s.states.values().filter(|s| s.asleep).count());
        out.counts = (c.kinds.len(), asleep, 0);
        out.time = c.drawn_at() / f64::from(TICK_RATE);
        out
    }
}

/// The bones of the fallen person at `pelvis`: each segment's from its entity, none until all in view.
fn fallen_bones(id: EntityId, pelvis: (DVec3, DQuat), c: &Connection) -> Option<Vec<Frame64>> {
    let poses = c.poses();
    let mut at = vec![None; bones::SEGMENT_NAMES.len()];
    at[0] = Some(pelvis);
    for (segment, kind) in &c.kinds {
        if let Kind::Segment { person, index, .. } = kind
            && *person == id
            && let (Some(slot), Some(pose)) = (at.get_mut(usize::from(*index)), poses.get(segment))
        {
            *slot = Some((pose.position, pose.orientation));
        }
    }
    let at: Option<Vec<(DVec3, DQuat)>> = at.into_iter().collect();
    Some(bones::fallen_bones(&at?))
}

/// A frame of `dt` seconds, `behind` after the last tick: time to each due tick, the time
/// after the last, and progress to the next. Deferred ticks (`behind` past a tick) are due at once (m1).
fn frame_ticks(behind: f64, dt: f64) -> (Vec<f64>, f64, f64) {
    let tick = 1.0 / f64::from(TICK_RATE);
    let mut left = dt.clamp(0.0, 0.25);
    let mut behind = behind.clamp(0.0, 0.25);
    let mut to_each = Vec::new();
    // (A tick due within rounding of the frame's end is due.)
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
