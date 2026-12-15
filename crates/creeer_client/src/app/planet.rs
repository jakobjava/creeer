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
            Start::Mech => {
                let (view, cam) = crate::bridge_site::mech_view()?;
                self.enter_site(view, cam, "Creëer: mechanical showcase");
                Ok(())
            }
        };
        self.screen.back = None;
        started
    }

    /// Opens the bridge site (G2.11, ADR-0039).
    pub(super) fn enter_bridge(&mut self) -> Result<(), String> {
        let (view, site) = crate::bridge_site::view()?;
        self.enter_site(
            view,
            crate::bridge_site::camera(&site),
            "Creëer: the bridge site",
        );
        Ok(())
    }

    fn enter_site(&mut self, view: PlanetView, cam: Camera, title: &str) {
        self.camera = cam;
        self.window.set_title(title);
        self.planet = Some(view);
        self.lighting_key = None;
        self.screen.back = Some(BACK);
    }

    /// Joins the dedicated server at `server` as `name`, walking from the start.
    pub(super) fn enter_connected(
        &mut self,
        server: std::net::SocketAddr,
        name: &str,
    ) -> Result<(), String> {
        let mut view = PlanetView::connect(server, name)?;
        view.walking = true;
        self.camera = view.orbit_camera();
        self.planet = Some(view);
        self.lighting_key = None;
        Ok(())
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
            let thrust = planet.thrust(walk, self.fly.thrusting());
            // Direct spatial hold and mechanical cranking (G3.1).
            planet
                .mech
                .update_crank(&self.camera, &planet.session.connection, self.fly.running());
            // Held Use: stream only for engaging heads on solids
            // (replicated predicate, paced ≤1/tick on change); else
            // ordinary repeat strikes. Same `aimed_now` as the bench.
            if planet.swing_held && planet.mech.left_held && !planet.mech.wheel.open {
                let aimed = planet
                    .carrying()
                    .then(|| planet.aimed_now(&self.camera))
                    .flatten()
                    .filter(|t| t.aimed.body.is_some())
                    .map(|t| creeer_net::message::Target {
                        body: t.aimed.body,
                        at: t.aimed.point,
                        seen: t.aimed.seen,
                    });
                let engages = aimed.as_ref().is_some_and(|t| {
                    let c = &planet.session.connection;
                    let load = c
                        .welcome
                        .as_ref()
                        .and_then(|w| c.kinds.get(&w.avatar))
                        .and_then(|k| match k {
                            creeer_net::entity::Kind::Character {
                                carries: Some(carried),
                                ..
                            } => Some(carried.load),
                            _ => None,
                        });
                    let head = load
                        .and_then(|id| c.items.get(&id))
                        .is_some_and(|l| l.drag_engages);
                    let solid = t
                        .body
                        .and_then(|b| c.kinds.get(&b))
                        .is_some_and(|k| matches!(k, creeer_net::entity::Kind::Solid(_)));
                    drag_stream::should_stream_drag(head, solid)
                });
                match aimed {
                    Some(target) if engages && self.drag_pacer.due(&target) => {
                        planet.send(creeer_net::message::Command::DragAim { target, held: true })
                    }
                    Some(_) if engages => {}
                    Some(_) | None if planet.session.connection.ready_to_swing() => {
                        planet.use_tool(&self.camera)
                    }
                    _ => {}
                }
            }
            drain_mech_queue(&mut planet.mech.queue, |cmd| {
                planet.session.command(cmd);
            });
            planet.holding.update_with_draft(
                &self.camera,
                &mut planet.session.connection,
                Some(&mut planet.draft),
            );
            planet
                .session
                .update(dt, (walk, self.fly.jumping(), thrust));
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
            drain_mech_queue(&mut planet.mech.queue, |cmd| {
                planet.session.command(cmd);
            });
            planet.session.update(dt, (DVec3::ZERO, false, DVec3::ZERO));
            planet.constrain_camera(&mut self.camera);
        }
        planet.advance_day(dt);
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
        if planet.walking {
            crate::crossings::draw_crossings(&mut self.lines, &self.camera, c);
        }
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
        );
        // First person: draw own body headless (`People::first_person`).
        if let Some(people) = &mut self.people {
            let own = (planet.session.connection.welcome.as_ref()).map(|w| w.avatar.0);
            people.own = own.filter(|_| planet.walking);
            people.first_person = own.filter(|_| planet.first_person && planet.walking);
            people.looking = Some(self.camera.forward());
            let drawn_people: Vec<_> = (snapshot.people.iter())
                .filter(|p| !(hide_own && Some(p.key) == own))
                .cloned()
                .collect();
            let ground = crate::people_ground::PlanetGround::new(
                &planet.terrain,
                &planet.session.connection,
            );
            // The made tools in hands as their pieces, as the world's made things are drawn.
            for (c, q, half, [r, g, b]) in people.draw(&drawn_people, dt, &ground, &mut self.scene)
            {
                let colour = [r, g, b].map(|x| f32::from(x) / 255.0);
                let material = creeer_render::Material::dielectric(colour, 0.85);
                physics_view::add_box(
                    &mut self.scene,
                    &self.meshes,
                    DVec3::ZERO,
                    (c, q, half),
                    material,
                    None,
                );
            }
            if people.first_person.is_some() && !hide_own {
                let eyes = (planet.eyes).follow(self.camera.position, people.eye(), dt);
                self.camera.position = eyes;
                planet.session.connection.eyes = Some(eyes);
            } else {
                planet.session.connection.eyes = None;
            }
        }
        planet.update_cover(&mut self.renderer, &self.camera);
        self.scene_build_times.push(build_start.elapsed());
        let mut sound = std::mem::take(&mut planet.sound);
        sound.frame(planet, &self.camera, self.people.as_ref(), dt);
        planet.sound = sound;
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
            // m7: the profiler's GPU times are fed on the planet too, as in
            // the demo and system frames.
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
        self.renderer.render(Frame {
            camera: &self.camera,
            scene: &self.scene,
            terrain: &planet.draw,
            terrain_frames: &[],
            lighting: &self.lighting,
            sky: Some(&sky),
            heatmap: stress.heatmap_when(available).as_ref(),
            lines: &self.lines,
            overlay: Some(OverlayFrame {
                primitives: &primitives,
                textures_delta: &mut output.textures_delta,
                pixels_per_point: output.pixels_per_point,
            }),
            clear_color: BACKGROUND,
        });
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

/// Sends everything the mech queue holds, in order, through `send` (round
/// 1/item 1: the ONE drain both the walking and fly branches call, so a
/// crank stop queued by a toggle reaches the server in the first fly frame).
/// One fly frame's camera move and drafting refresh (m14): flying speed
/// follows the height above the ground (the wheel sets how many heights per
/// second; 10 m/s base speed is one height per second at 10 m), and the stake
/// preview and measuring tape refresh exactly once, aimed with the camera
/// after the move — pinning never uses a preview frozen before the toggle,
/// nor one aimed with the pre-move camera.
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
