//! The planet sandbox mode of the app (F3; a client of a server since F5): enter it (a
//! singleplayer game, or a dedicated server's), leave it, walk or fly, and draw a frame.

use super::*;
use crate::bindings::Action;
use crate::planet_ui::Request;
use crate::planet_view::PlanetView;

/// How the game starts (`main.rs`).
#[derive(Debug, Default)]
pub(crate) enum Start {
    #[default]
    Demo,
    Connect(std::net::SocketAddr, String),
    Bridge,
    Mech,
    Cog,
    Board(bool), // with a blank for a drawn part, not a board
    Forge,
    Sawmill,
    Woodworking,
}

const BACK: &str = "Back to the tech sandbox";
const WALK: f64 = 3.0;
const RUN: f64 = 6.5;

impl Running {
    pub(super) fn enter_planet(&mut self) {
        let creative = std::env::args().any(|a| a == "--creative");
        match PlanetView::singleplayer(creative) {
            Ok(view) => {
                self.camera = view.orbit_camera();
                self.planet = Some(view);
                self.lighting_key = None;
                self.screen.back = Some(BACK);
            }
            Err(e) => eprintln!("could not load the planet: {e}"),
        }
    }

    pub(super) fn start(&mut self, start: Start) -> Result<(), String> {
        let started = match start {
            Start::Demo => Ok(()),
            Start::Connect(server, name) => self.enter_connected(server, &name),
            Start::Bridge => self.enter_bridge(),
            Start::Mech => crate::bridge_site::mech_view()
                .map(|(v, c)| self.enter_site(v, c, "Creëer: mechanical showcase")),
            Start::Cog => self.enter_cog(),
            Start::Board(drawing) => crate::board_site::view(drawing).map(|(v, site, camera)| {
                self.enter_site(v, camera, "Creëer: one board");
                if let Some(script) = &mut self.script {
                    script.site = Some(site);
                }
            }),
            Start::Woodworking => crate::woodworking_site::view().map(|(v, s)| {
                self.enter_site(v, crate::cog_site::camera(&s), "Creëer: woodworking")
            }),
            Start::Forge => crate::forge_site::view().map(|(v, s)| {
                self.enter_site(v, crate::forge_site::camera(&s), "Creëer: forge clearing")
            }),
            Start::Sawmill => crate::sawmill_site::view().map(|(v, s)| {
                self.enter_site(
                    v,
                    crate::sawmill_site::camera(&s),
                    "Creëer: sawmill clearing",
                )
            }),
        };
        self.screen.back = None;
        started
    }

    /// Opens the bridge site (G2.11, ADR-0039).
    pub(super) fn enter_bridge(&mut self) -> Result<(), String> {
        let (v, s) = crate::bridge_site::view()?;
        self.enter_site(v, crate::bridge_site::camera(&s), "Creëer: the bridge site");
        Ok(())
    }
    /// Opens the cog bench (G3.1 phase 2 step 3) by hand, fresh and unsaved.
    pub(super) fn enter_cog(&mut self) -> Result<(), String> {
        let (v, s) = crate::cog_site::view()?;
        self.enter_site(v, crate::cog_site::camera(&s), "Creëer: the cog bench");
        Ok(())
    }
    fn enter_site(&mut self, view: PlanetView, cam: Camera, title: &str) {
        self.camera = cam;
        self.window.set_title(title);
        self.planet = Some(view);
        self.lighting_key = None;
        self.screen.back = Some(BACK);
    }

    /// An action of the planet game (`PlanetView::act`). Returns whether it was one.
    pub(super) fn planet_act(&mut self, action: Action) -> bool {
        if let Some(planet) = &mut self.planet {
            planet.act(action, &self.camera)
        } else {
            false
        }
    }

    /// The steering of what the hands hold, while on the planet (G2.10).
    pub(super) fn holding(&mut self) -> Option<&mut crate::holding::Holding> {
        self.planet.as_mut().map(|p| &mut p.holding)
    }

    /// Back to the tech demo.
    pub(super) fn leave_planet(&mut self) {
        self.planet = None;
        self.screen.back = None;
        self.window.set_title("Creëer — tech sandbox");
        self.camera = demo::camera_preset("overview", self.scene_origin()).expect("preset exists");
        self.lighting_key = None;
    }

    /// One frame of the planet sandbox.
    pub(super) fn planet_frame(&mut self, dt: Duration) {
        let dt = dt.as_secs_f64();
        let Some(planet) = &mut self.planet else {
            return;
        };
        // Whether the player's own body is not drawn: the camera at its eyes, or near them.
        let mut hide_own = false;
        // 2D drafting (G3.0) and the measuring tape refresh in both walk and
        // fly, exactly once a frame (m14): walking refreshes here, from the
        // camera as the last frame left it (a click re-aims, so the pin is
        // exact either way); flying refreshes only after its move, below, with
        // the post-move camera — never twice.
        if planet.walking {
            planet
                .draft
                .update(&self.camera, &planet.session.connection);
        }
        if planet.walking {
            // The keys steer the avatar; the camera follows it.
            self.fly.look(&mut self.camera);
            let speed = if self.fly.running() { RUN } else { WALK };
            let walk = planet.walk(&self.camera, self.fly.walk_axes(), speed);
            let walk = (planet.work.walk()).unwrap_or_else(|| planet.holding.steps_up(walk));
            let thrust = planet.thrust(walk, self.fly.thrusting());
            // Direct spatial hold and mechanical cranking (G3.1).
            planet
                .mech
                .update_crank(&self.camera, &planet.session.connection, self.fly.running());
            // Held Use: stream only for engaging heads on solids, paced.
            let working = planet.work.is_active();
            if planet.swing_held && !working && planet.mech.left_held && !planet.mech.wheel.open {
                drag_stream::held_use(planet, &self.camera, &mut self.drag_pacer);
            }
            drain_mech_queue(&mut planet.mech.queue, |cmd| {
                planet.session.command(cmd);
            });
            planet.aims_from(&self.camera);
            planet.holding.update_with_draft(
                &self.camera,
                &mut planet.session.connection,
                Some(&mut planet.draft),
            );
            planet
                .session
                .update(dt, (walk, self.fly.jumping(), thrust));
            planet.work_frame(dt, &self.camera);
            hide_own = planet.follow(&mut self.camera, dt);
        } else {
            // Flying speed follows the height above the ground, and the stake
            // preview (and measuring tape) refresh once, after the move.
            let altitude = planet.altitude(self.camera.position);
            fly_move_and_draft_refresh(
                &mut self.fly,
                altitude,
                &mut planet.draft,
                &mut self.camera,
                &planet.session.connection,
                dt,
            );
            // Round 1/item 1: the fly branch drains too — a crank stop queued
            // by the walk->fly toggle (or focus loss) reaches the server now,
            // not when walking resumes.
            drain_fly_queue(planet);
            planet.session.update(dt, (DVec3::ZERO, false, DVec3::ZERO));
            planet.constrain_camera(&mut self.camera);
        }
        planet.advance_day(dt);
        crate::sleep_ui::sync_sky(planet);
        planet.update_terrain(&mut self.renderer, self.camera.position);

        let build_start = Instant::now();
        self.scene.clear();
        self.lines.clear();
        // Drawn where the connection has everything now (it interpolates).
        let mut snapshot = planet.snapshot();
        // What a creative server shows of what is built: the overlay draws the structures.
        let stress = planet.stress;
        let seen = planet.session.inspection(stress.on);
        self.screen.creative = seen.is_some();
        let seen = seen.unwrap_or_default();
        // m12: every stress drawing decision keys on the same inspection
        // availability that gates the data, never the local toggle alone.
        let available = planet.session.inspection_available();
        stress.leave_out_when(&mut snapshot, available);
        physics_view::draw(
            &mut self.scene,
            &self.meshes,
            DVec3::ZERO,
            (&snapshot, &snapshot, 1.0),
            Overlay::Off,
        );
        let c = &planet.session.connection;
        stress.draw_when(&mut self.scene, &self.meshes, c, &seen, available);
        planet.draft.draw_world(&mut self.lines, c);
        crate::mech_view::draw(
            &mut self.scene,
            &mut self.lines,
            &self.meshes,
            &mut planet.mech.meshes,
            &mut self.renderer.meshes,
            &planet.session.connection,
        );
        let c = &planet.session.connection;
        planet.mech.draw_preview(&mut self.lines, &self.camera, c);
        crate::solid_view::SolidView::draw_planet(
            planet,
            &mut self.renderer.meshes,
            &mut self.scene,
            dt,
        );
        // First person: draw own body headless (`People::first_person`).
        if let Some(people) = &mut self.people {
            let own = (planet.session.connection.welcome.as_ref()).map(|w| w.avatar.0);
            people.own = own.filter(|_| planet.walking);
            people.first_person = own.filter(|_| planet.first_person && planet.walking);
            people.looking = Some(self.camera.forward());
            people.stays = planet.session.connection.eyes.filter(|_| planet.eyes.stays);
            let c = &planet.session.connection;
            (planet.holding).lay_easily(&self.camera, c, &people.animator);
            people.working = (planet.work.hands(c)).or_else(|| planet.holding.putting_down(c));
            let drawn_people: Vec<_> = (snapshot.people.iter())
                .filter(|p| !(hide_own && Some(p.key) == own))
                .cloned()
                .collect();
            let ground = crate::people_ground::PlanetGround::new(
                &planet.terrain,
                &planet.session.connection,
            );
            people.draw_with(&drawn_people, dt, &ground, &mut self.scene, &self.meshes);
            for p in (snapshot.people.iter()).filter(|p| hide_own && Some(p.key) == own) {
                physics_view::draw_things(&mut self.scene, &self.meshes, DVec3::ZERO, &p.in_hand);
            }
            planet.session.connection.trunk = people.own.and_then(|key| people.trunk(key));
            planet.work.head = people.eye();
            let close = planet.bench.is_active() || planet.work.is_active();
            if people.first_person.is_some() && !hide_own && !close {
                let on = planet.stays_on();
                let on = people.steadied().or(on);
                (planet.eyes).watch(&mut self.camera, on, people.eye(), dt);
                planet.session.connection.eyes = Some(self.camera.position);
            } else {
                planet.session.connection.eyes = None;
            }
        }
        // (From where the eyes are now: before, it lay a hand's breadth beside the crosshair.)
        planet.draw_cut_line(&mut self.lines, &self.camera);
        planet.update_cover(&mut self.renderer, &self.camera);
        self.scene_build_times.push(build_start.elapsed());
        let mut sound = std::mem::take(&mut planet.sound);
        sound.frame(planet, &self.camera, self.people.as_ref(), dt);
        planet.sound = sound;
        self.spark_fx
            .update(planet, &mut self.lines, &self.camera, dt);
        let sky = planet.sky();
        let sun = planet.sun_direction();
        let (height, up) = sky.height_and_up(self.camera.position);
        let elevation = creeer_math::det::asin(up.dot(sun).clamp(-1.0, 1.0)).to_degrees();
        let stale = self.lighting_key.is_none_or(|(h, e)| {
            (height - h).abs() > (0.02 * h.abs()).max(1.0) || (elevation - e).abs() > 0.2
        });
        if stale {
            self.lighting = sky.lighting(self.camera.position, sun, &Lighting::default());
            self.lighting_key = Some((height, elevation));
        }
        self.lighting.sun_direction = sun;
        self.lighting.up = up;

        let raw_input = self.egui_state.take_egui_input(&self.window);
        let ctx = self.egui_ctx.clone();
        // The server's ticks when this process hosts it.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ticks
        let (tick_times, tick) = planet.session.tick_times().unwrap_or_else(|| {
            (
                TimingStats::new(1),
                planet.session.connection.drawn_at().max(0.0) as u64,
            )
        });
        let mut request = Request::None;
        let mut asked = crate::menu::Asked::default();
        let mut output = ctx.run_ui(raw_input, |ui| {
            // m7: feed profiler GPU times on the planet too.
            self.profiler.set_gpu(self.renderer.gpu_times());
            let perf = PerfInfo {
                frame_times: &self.frame_times,
                tick_times: &tick_times,
                tick_rate_hz: TICK_RATE_HZ,
                tick,
                adapter: &self.adapter_label,
            };
            (request, asked) = crate::hud::game_screen(
                ui.ctx(),
                planet,
                &self.camera,
                (&perf, &mut self.profiler),
                (&mut self.game, &mut self.screen),
                (&seen, tick),
            );
        });
        if self.captured {
            // Prevent egui_winit from re-showing the cursor after a UI window (like the drafting
            // pad) closes and the cursor icon transitions back to Default.
            output.platform_output.cursor_icon = egui::CursorIcon::None;
        }
        self.egui_state
            .handle_platform_output(&self.window, output.platform_output);
        if self.captured {
            self.window.set_cursor_visible(false);
        }
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        let heatmap = stress.heatmap_when(available);
        let frame = Frame {
            camera: &self.camera,
            scene: &self.scene,
            terrain: &planet.draw,
            terrain_frames: &[],
            lighting: &self.lighting,
            sky: Some(&sky),
            heatmap: heatmap.as_ref(),
            lines: &self.lines,
            overlay: Some(OverlayFrame {
                primitives: &primitives,
                textures_delta: &mut output.textures_delta,
                pixels_per_point: output.pixels_per_point,
            }),
            clear_color: BACKGROUND,
        };
        match self.script.as_mut().and_then(script::Script::picture) {
            Some(file) => script::save(&self.renderer.capture(frame), &file),
            // (A hidden window is shown a few times a second only.)
            None if self.script.is_some() => self.renderer.render_offscreen(frame),
            None => self.renderer.render(frame),
        }
        // m13: a wheel-opened overlay releases held keys like the key paths.
        if self.screen.wheel_release_keys {
            self.screen.wheel_release_keys = false;
            self.release_keys();
        }
        match request {
            Request::None => {}
            Request::Leave => self.leave_planet(),
            Request::Orbit => {
                if let Some(planet) = &self.planet {
                    self.camera = planet.orbit_camera();
                }
            }
        }
        self.menu_asked(asked);
    }
}

/// One fly frame's camera move (altitude-scaled speed) and post-move drafting refresh (m14).
pub(super) fn fly_move_and_draft_refresh(
    fly: &mut crate::fly_camera::FlyCamera,
    altitude: f64,
    draft: &mut crate::draft_site::Drafting,
    camera: &mut Camera,
    connection: &creeer_server::client::Connection,
    dt: f64,
) {
    let base = fly.speed;
    fly.speed = base * altitude.max(2.0) / 10.0;
    fly.update(camera, dt);
    fly.speed = base;
    draft.update(camera, connection);
}

/// The fly branch's queue drain (round 3 item 2, restored from g3).
pub(super) fn drain_fly_queue(planet: &mut PlanetView) {
    drain_mech_queue(&mut planet.mech.queue, |cmd| planet.session.command(cmd));
}

pub(super) fn drain_mech_queue(
    queue: &mut Vec<creeer_net::message::Command>,
    mut send: impl FnMut(creeer_net::message::Command),
) {
    for cmd in queue.drain(..) {
        send(cmd);
    }
}

#[cfg(test)]
#[path = "planet_frame_tests.rs"]
mod tests;
