//! The planet sandbox in the client: streamed terrain, replicated world, avatar, and tools.

use crate::physics_sandbox::PhysicsSnapshot;
use crate::planet_net::PlanetSession;
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Command;
use creeer_render::{Atmosphere, Camera, Renderer, SeaSurface, Sky, TerrainMeshData};
use creeer_terrain::Terrain;
use creeer_terrain::stream::{StreamSettings, Streamer};
use std::sync::Arc;

/// Lowest height of the camera above the ground (m).
const CAMERA_CLEARANCE: f64 = 1.5;
/// Farthest a tool reaches (m).
pub const TOOL_REACH: f64 = 400.0;

/// What a click does at the crosshair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// Remove a ball of rock (2 m radius).
    Dig,
    /// Add a ball of rock.
    Fill,
    /// Bore a tunnel 12 m into the terrain along the view.
    Tunnel,
    /// Drop a crate.
    Crate,
    /// Drop a box light enough to carry (G1.4f).
    Box,
    /// Drop a ball.
    Ball,
    /// Put down a steel frame.
    Frame,
    /// Build a powerhouse (its tank, turbine, generator and cells: F6.8's machine).
    Powerhouse,
}

impl Tool {
    /// All tools with their names.
    pub const ALL: [(Self, &'static str); 8] = [
        (Self::Dig, "dig"),
        (Self::Fill, "fill"),
        (Self::Tunnel, "tunnel"),
        (Self::Crate, "crate"),
        (Self::Box, "box"),
        (Self::Ball, "ball"),
        (Self::Frame, "frame"),
        (Self::Powerhouse, "powerhouse"),
    ];
}

/// The running planet sandbox.
pub struct PlanetView {
    /// The planet's terrain as this client has it (shared with the terrain workers).
    pub terrain: Arc<Terrain>,
    /// The game.
    pub session: PlanetSession,
    /// Whether the player walks their avatar (else the camera flies free).
    pub walking: bool,
    /// Seen from the avatar's eyes (G2.10: building is done in first person), or from behind.
    pub first_person: bool,
    /// Left click held after it began a swing: it swings again as each swing ends, until
    /// let go (the user, 2026-12-11: "hold left click and swing continuously like in
    /// minecraft").
    pub swing_held: bool,
    /// Whether the inventory window is shown (G1.6a), and what lies loose about (G1.6c).
    pub inventory: bool,
    pub loose: Option<crate::loose_view::LooseView>,
    /// The crosshair target at the last camera pose and drawn tick, computed once and
    /// reused by the HUD, the sounds, the swing and the click in that frame
    /// (`planet_aim::aimed_now`).
    pub aim_cache: std::cell::RefCell<
        Option<(DVec3, DVec3, u64, Option<crate::planet_aim::Target>)>,
    >,
    /// The trees about (G1.7), and the decoratives on the ground (G2.11).
    pub trees: Option<crate::tree_view::TreeView>,
    pub cover: Option<crate::ground_cover::GroundCover>,
    /// Steering holds (G2.10), 2D drafting (G3.0), solids (ADR-0046), and mech (G3.1).
    pub holding: crate::holding::Holding,
    /// Shift held (the run key, reused as the staking wheel's fine/lift modifier).
    pub shift: bool,
    pub draft: crate::draft_site::Drafting,
    pub mech: crate::mech_ui::MechPlacer,
    pub solids: crate::solid_view::SolidView,
    /// Third-person camera boom and first-person eye smoothing (G2.11).
    pub boom: crate::planet_camera::Boom,
    pub eyes: crate::planet_camera::Eyes,
    streamer: Streamer<TerrainMeshData>,
    /// Edit count and generation the streamed chunks reflect.
    seen_edits: (u64, usize),
    /// Terrain chunks to draw this frame, with their cap faces.
    pub draw: Vec<(u64, u8)>,
    /// Active tool.
    pub tool: Tool,
    /// Rock used by the fill tool.
    pub fill_rock: u16,
    /// Time of day as a fraction of the sidereal day (0 = sun over +X).
    pub day_fraction: f64,
    /// How much faster than real time the sun moves.
    pub day_speed: f64,
    /// The fastener chosen to fasten parts with (G2.3).
    pub fastening: crate::fastening::Fastening,
    /// What is heard (G2.11, ADR-0037), and its volumes (`Sounds::set_volumes`).
    pub sound: crate::sounds::Sounds,
    /// The stress overlay, a creative server's (G2.11, ADR-0039: O).
    pub stress: crate::stress_view::StressView,
}

impl std::fmt::Debug for PlanetView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlanetView")
            .field("planet", &self.terrain.planet().name)
            .field("streamer", &self.streamer)
            .finish_non_exhaustive()
    }
}

pub use crate::terrain_mesh::render_mesh;

impl PlanetView {
    /// A singleplayer game on the reference planet (its server hosted in this process),
    /// creative or survival (G1.6b).
    ///
    /// # Errors
    /// If the planet cannot be loaded.
    pub fn singleplayer(creative: bool) -> Result<Self, String> {
        let (session, terrain) = PlanetSession::singleplayer(creative)?;
        Ok(Self::new(session, terrain))
    }

    /// A singleplayer game of `world` (`PlanetSession::hosting`).
    ///
    /// # Errors
    /// If the planet cannot be loaded.
    pub fn hosting(world: creeer_server::ServerWorld) -> Result<Self, String> {
        let (session, terrain) = PlanetSession::hosting(world)?;
        Ok(Self::new(session, terrain))
    }

    /// A game on the dedicated server at `server`, as `name`.
    ///
    /// # Errors
    /// If it cannot be joined.
    pub fn connect(server: std::net::SocketAddr, name: &str) -> Result<Self, String> {
        let (session, terrain) = PlanetSession::connect(server, name)?;
        Ok(Self::new(session, terrain))
    }

    fn new(session: PlanetSession, terrain: Arc<Terrain>) -> Self {
        let streamer = Streamer::new(Arc::clone(&terrain), StreamSettings::default(), render_mesh);
        let fill_rock = terrain.planet().geology.rocks.rock("granite").unwrap_or(0);
        Self {
            session,
            walking: false,
            first_person: true,
            swing_held: false,
            inventory: false,
            holding: crate::holding::Holding::default(),
            shift: false,
            draft: crate::draft_site::Drafting::default(),
            mech: crate::mech_ui::MechPlacer::default(),
            solids: crate::solid_view::SolidView::default(),
            boom: crate::planet_camera::Boom::default(),
            eyes: crate::planet_camera::Eyes::default(),
            aim_cache: std::cell::RefCell::new(None),
            loose: crate::loose_view::LooseView::new(&terrain),
            trees: crate::tree_view::TreeView::new(&terrain),
            cover: Some(crate::ground_cover::GroundCover::new(&terrain)),
            streamer,
            seen_edits: (0, 0),
            draw: Vec::new(),
            tool: Tool::Dig,
            fill_rock,
            day_fraction: 0.05,
            day_speed: 1.0,
            fastening: crate::fastening::Fastening::from_data(),
            sound: crate::sounds::Sounds::default(),
            stress: crate::stress_view::StressView::default(),
            terrain,
        }
    }

    /// Asks the world for something.
    pub fn send(&mut self, command: Command) {
        self.session.command(command);
    }

    /// What there is to draw now.
    pub fn snapshot(&self) -> PhysicsSnapshot {
        let mut out = self.session.snapshot();
        // What lies loose, as boxes in its colours (G1.6c).
        if let Some(loose) = &self.loose {
            let rocks = &self.terrain.planet().geology.rocks;
            loose.draw(&mut out, &self.session.connection, rocks);
        }
        if let Some(trees) = &self.trees {
            trees.draw(&mut out, &self.session.connection);
        }
        // The reach for a just-grabbed thing, before the server tells the hands.
        crate::held_load::predict_own(self, &mut out);
        out
    }

    /// Chunks in memory, and still to come (queued or being built).
    pub fn streaming(&self) -> (usize, usize) {
        (self.streamer.cached(), self.streamer.outstanding())
    }

    /// Streams terrain for `camera`: uploads finished chunks, frees evicted ones, rebuilds
    /// chunks the simulation's edits touched, and chooses the chunks to draw.
    pub fn update_terrain(&mut self, renderer: &mut Renderer, camera: DVec3) {
        let generation = self.session.connection.edits_generation;
        if let Some(loose) = &mut self.loose {
            let edits = (generation, self.session.connection.edits.log().len());
            loose.update(&self.terrain, camera, edits);
        }
        self.update_trees(camera);
        // Where edits were added, replaced (each version) or dropped: drawn anew there only
        // (a dig spot's brush grows with every blow, G2.9).
        let dirty = std::mem::take(&mut self.session.connection.edits_dirty);
        if let Some(cover) = &mut self.cover {
            cover.invalidate_edits(self.seen_edits.0 != generation, &dirty);
        }
        for edit in &dirty {
            self.streamer.invalidate_edit(edit);
        }
        self.seen_edits = (generation, self.terrain.edits().len());
        let update = self.streamer.update(camera);
        for (key, mesh) in &update.ready {
            renderer.insert_terrain(key.id(), key.origin(), mesh);
        }
        for key in &update.evicted {
            renderer.remove_terrain(key.id());
        }
        self.draw.clear();
        self.draw
            .extend(update.draw.iter().map(|(key, caps)| (key.id(), *caps)));
        let look = crate::ground_look::GroundLook::current();
        renderer.set_ground_layers(&look.drawn());
        renderer.set_canopy(look.canopy, crate::ground_look::TREES_DRAWN);
    }

    /// Height of `p` above the ground below it (m; negative underground).
    pub fn altitude(&self, p: DVec3) -> f64 {
        self.terrain.density(p)
    }

    /// The walk asked of the avatar: `forward` and `right` (−1 to 1 each) along the camera's
    /// heading on the avatar's horizon, at `speed` (m/s).
    pub fn walk(&self, camera: &Camera, (forward, right): (f64, f64), speed: f64) -> DVec3 {
        let Some(avatar) = self.session.connection.avatar() else {
            return DVec3::ZERO;
        };
        let up = avatar.position.normalize();
        let flat = |v: DVec3| (v - up * v.dot(up)).normalize_or_zero();
        (flat(camera.forward()) * forward + flat(camera.right()) * right).normalize_or_zero()
            * speed
    }

    /// The jetpack's thrust asked for (a fraction of its most): up, leaning the way `walk` goes,
    /// while `on`.
    pub fn thrust(&self, walk: DVec3, on: bool) -> DVec3 {
        let Some(avatar) = self.session.connection.avatar().filter(|_| on) else {
            return DVec3::ZERO;
        };
        (avatar.position.normalize() + walk.normalize_or_zero() * 0.4).clamp_length_max(1.0)
    }

    /// Keeps the camera level with the local horizon and above the ground.
    pub fn constrain_camera(&self, camera: &mut Camera) {
        let up = camera.position.normalize();
        camera.level_to(up);
        let height = self.altitude(camera.position);
        if height < CAMERA_CLEARANCE {
            camera.position += up * (CAMERA_CLEARANCE - height);
        }
    }

    /// Unit vector towards the sun in the planet frame.
    pub fn sun_direction(&self) -> DVec3 {
        self.sun_direction_at(self.day_fraction)
    }

    /// Unit vector towards the sun at time of day `fraction`: it turns about the axis
    /// opposite to the planet's spin.
    pub fn sun_direction_at(&self, fraction: f64) -> DVec3 {
        DQuat::from_rotation_y(-std::f64::consts::TAU * fraction) * DVec3::X
    }

    /// Advances the time of day by a frame of `dt` seconds.
    pub fn advance_day(&mut self, dt: f64) {
        let day = self.terrain.planet().sidereal_day;
        self.day_fraction = (self.day_fraction + dt * self.day_speed / day).rem_euclid(1.0);
    }

    /// The planet's sky: an Earth-like atmosphere scaled to its radius.
    pub fn sky(&self) -> Sky {
        let planet = self.terrain.planet();
        let sea = planet.ocean.map(|_| SeaSurface {
            polar_radius: planet.datum.polar_radius,
            equatorial_radius: planet.datum.equatorial_radius(),
            axis: DVec3::Y,
            color: SeaSurface::OCEAN,
        });
        Sky {
            atmosphere: Atmosphere::earthlike(planet.radius),
            planet_center: DVec3::ZERO,
            sun_irradiance: [3.6, 3.4, 3.1],
            star_brightness: 1.0,
            sea,
        }
    }

    /// Where the view ray from `origin` along `dir` meets the ground, if within `reach`.
    pub fn raycast(&self, origin: DVec3, dir: DVec3, reach: f64) -> Option<DVec3> {
        let mut t = 0.0;
        while t < reach {
            let p = origin + dir * t;
            let d = self.terrain.density(p);
            if d < 0.02 {
                return Some(p);
            }
            // The density is the height above the ground: on slopes it overestimates the
            // distance, so step only part of it.
            t += (0.35 * d).max(0.05);
        }
        None
    }

    /// Flying, applies the sandbox tool where the camera looks. Walking (never the sandbox tool,
    /// G2.11 Q), with a tool or anything in the hands strikes what the crosshair is on within
    /// reach (G1.4e, G1.6d); with bare hands, digs the ground within reach (G1.5).
    pub fn use_tool(&mut self, camera: &Camera) {
        let armed = self.carrying();
        let target = (self.walking.then(|| self.aimed_now(camera)))
            .flatten()
            .filter(|t| t.in_reach && (armed || t.aimed.body.is_none() && t.loose.is_none()));
        if self.walking {
            let can = armed || target.as_ref().is_some_and(|t| t.tree.is_none());
            match target.map(|t| (t.loose, t.tree, t.aimed)).filter(|_| can) {
                Some((Some(loose), _, aimed)) => {
                    self.session.connection.strike_loose(loose, Some(aimed))
                }
                Some((_, Some((tree, _z)), aimed)) => {
                    self.session
                        .connection
                        .strike_tree(tree, aimed, camera.forward())
                }
                Some((.., aimed)) => self.session.connection.strike(aimed),
                None => return,
            }
            self.swing_held = true;
            return;
        }
        let dir = camera.forward();
        let Some(hit) = self.raycast(camera.position, dir, TOOL_REACH) else {
            return;
        };
        let up = hit.normalize();
        use creeer_terrain::edits::{Brush, Edit};
        let edit = match self.tool {
            Tool::Dig => Edit::Dig(Brush::Sphere {
                center: hit,
                radius: 2.0,
            }),
            Tool::Fill => Edit::Fill(
                Brush::Sphere {
                    center: hit + up * 1.0,
                    radius: 2.0,
                },
                self.fill_rock,
            ),
            Tool::Tunnel => Edit::Dig(Brush::Capsule {
                a: hit - dir * 0.5,
                b: hit + dir * 12.0,
                radius: 2.5,
            }),
            Tool::Crate => return self.send(Command::Crate(hit + up * 2.0)),
            Tool::Box => return self.send(Command::Box(hit + up * 0.5)),
            Tool::Ball => return self.send(Command::Ball(hit + up * 2.0)),
            // The server lifts it clear of the ground (on a slope, of its corners too).
            Tool::Frame => return self.send(Command::Frame(hit)),
            Tool::Powerhouse => return self.send(Command::Powerhouse(hit)),
        };
        self.session.edit(edit);
    }

    /// A camera far out in space, looking at the sunlit side of the planet.
    pub fn orbit_camera(&self) -> Camera {
        let sun = self.sun_direction();
        let toward = (sun + DVec3::Y * 0.35).normalize();
        place(toward * (self.terrain.planet().radius * 3.2), -toward)
    }

    /// A camera `height` metres above ground along `up`, facing `heading` and pitched `pitch` rad.
    pub fn ground_camera(&self, up: DVec3, height: f64, heading: DVec3, pitch: f64) -> Camera {
        let up = up.normalize();
        let ground =
            up * (self.terrain.planet().datum.radius(up) + self.terrain.surface_height(up));
        let (s, c) = det::sin_cos(pitch);
        place(ground + up * height, heading * c - up * s)
    }
}
pub use crate::planet_camera::{place, place_up};
