//! The interactive tech sandbox: window, input, simulation thread and UI.

use super::*;

mod boot;
mod content_reload;
pub(crate) mod drag_stream;
mod input;
pub(crate) mod menu;
mod planet;
mod planet_act;
mod sandbox_ui;
mod script;
mod script_seek;
mod start;
pub(crate) mod system;

#[derive(Default)]
pub(crate) struct App {
    running: Option<Running>,
    pub(crate) error: Option<String>,
    pub(crate) start: Start,
}
pub(crate) use start::Start;

#[derive(Debug)]
struct Settings {
    vsync: bool,
    tick_delay_ms: f32,
    far_origin: bool,
    factory: bool,
    sun_elevation: f64,
    shadows: ShadowQuality,
    overlay: Overlay,
}

struct Running {
    /// Who plays instead of a person, if a script does (`script.rs`).
    script: Option<script::Script>,
    window: Arc<Window>,
    renderer: Renderer,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    sim: SimThread<OrbitSandbox>,
    physics: physics_view::PhysicsView,
    /// F6's benches: circuits, drivetrains, the lab, water and controls.
    circuit: crate::circuit_bench::CircuitBench,
    drive: crate::drive_bench::DriveBench,
    lab: crate::lab::Lab,
    water: crate::water_bench::WaterBench,
    controls: crate::control_panel::ControlPanel,
    powerhouse: crate::powerhouse_panel::PowerhousePanel,
    /// The players' characters (G1.3e), where the packs have the engineer.
    people: Option<crate::people::People>,
    /// The profiler window (F9).
    profiler: crate::profiler_ui::ProfilerWindow,
    /// The planet sandbox, when it is open (instead of the tech demo).
    planet: Option<crate::planet_view::PlanetView>,
    /// The solar-system sandbox, when it is open.
    system: Option<crate::system_view::SystemView>,
    drag_pacer: drag_stream::DragPacer,
    spark_fx: crate::spark_fx::SparkFx,
    meshes: DemoMeshes,
    scene: Scene,
    lines: DebugLines,
    lighting: Lighting,
    /// (camera height, sun elevation) the lighting was last computed for.
    lighting_key: Option<(f64, f64)>,
    camera: Camera,
    fly: FlyCamera,
    looking: bool,
    occluded: bool,
    frame_times: TimingStats,
    scene_build_times: TimingStats,
    sim_speed: RateMeter,
    started: Instant,
    last_frame: Instant,
    settings: Settings,
    /// The player's settings and their file; menu/debug/kit state is beside it.
    game: crate::settings::GameSettings,
    game_file: Option<std::path::PathBuf>,
    screen: crate::menu::Screen,
    captured: bool,
    quit: bool,
    adapter_label: String,
    /// The data packs' watcher, and what its last reload did.
    watcher: creeer_data::Watcher,
    content: content_reload::ContentStatus,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match Running::new(event_loop) {
            Ok(mut running) => {
                if let Err(e) = running.start(std::mem::take(&mut self.start)) {
                    self.error = Some(e);
                    event_loop.exit();
                }
                self.running = Some(running);
            }
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(app) = &mut self.running else {
            return;
        };
        let response = app.egui_state.on_window_event(&app.window, &event);
        match event {
            WindowEvent::CloseRequested => {
                app.window_closing();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => app.renderer.resize(size.width, size.height),
            WindowEvent::Occluded(occluded) => app.occluded = occluded,
            WindowEvent::Focused(false) => app.focus_lost(),
            // Keys and buttons, through the controls' table (`input.rs`).
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let pressed = event.state == ElementState::Pressed;
                    let waiting = app.screen.rebinding.is_some();
                    let tab = code == winit::keyboard::KeyCode::Tab;
                    let typing = app.egui_ctx.egui_wants_keyboard_input();
                    let on_ui =
                        !app.captured && !waiting && (typing || (response.consumed && !tab));
                    if !(pressed && on_ui) {
                        app.input(crate::bindings::Input::Key(code), pressed);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                let on_ui = !app.captured
                    && app.screen.rebinding.is_none()
                    && (response.consumed || app.egui_ctx.egui_wants_pointer_input());
                // m3: a consumed click while rebinding cancels it instead of
                // binding the click; the button under it still presses.
                if self::menu::rebind_click_cancels(
                    app.screen.rebinding.is_some(),
                    pressed,
                    response.consumed,
                ) {
                    app.screen.rebinding = None;
                } else if !(pressed && on_ui) {
                    app.input(crate::bindings::Input::Mouse(button), pressed);
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !response.consumed => {
                app.wheel(match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y / 50.0,
                });
            }
            WindowEvent::RedrawRequested => app.frame(),
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(app), DeviceEvent::MouseMotion { delta }) = (&mut self.running, event) {
            app.mouse_moved(delta);
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(app) = &mut self.running {
            if app.quit {
                event_loop.exit();
            }
            // (A hidden window is never asked to redraw: a scripted game's frames are its own.)
            if app.script.is_some() {
                return app.scripted_frame();
            }
            app.window.request_redraw();
        }
    }
}

impl Running {
    fn frame(&mut self) {
        // m5: occluded — no frame built; occluded_tick re-bases the clock.
        if occluded_tick(&mut self.last_frame, self.occluded) {
            return;
        }
        self.watch_content();
        self.apply_settings();
        let now = Instant::now();
        let dt = now - self.last_frame;
        self.last_frame = now;
        // m4: the F6 demo benches step only in the demo, never unseen.
        step_demo_benches(
            self.planet.is_some(),
            self.system.is_some(),
            dt.as_secs_f64(),
            |d| {
                self.circuit.advance(d);
                self.drive.advance(d);
                self.lab.advance(d);
                self.water.advance(d);
                self.controls.advance(d);
                self.powerhouse.advance(d);
            },
        );
        self.frame_times.push(dt);
        if self.planet.is_some() {
            self.planet_frame(dt);
            return;
        }
        if self.system.is_some() {
            self.system_frame(now, dt);
            return;
        }
        self.fly.update(&mut self.camera, dt.as_secs_f64());
        let published = self.sim.latest();
        self.sim_speed.record(now, published.current.time);
        let origin = self.scene_origin();
        let sky = demo::sky(origin);
        self.update_lighting(&sky);
        let build_start = Instant::now();
        let demo = DemoFrame {
            origin,
            time: (now - self.started).as_secs_f64(),
            orbits: OrbitView {
                previous: &published.previous,
                current: &published.current,
                alpha: published.alpha(now),
            },
            factory: self.settings.factory,
            overlay: self.settings.overlay,
        };
        demo::build(&mut self.scene, &mut self.lines, &self.meshes, &demo);
        self.physics.draw(
            &mut self.scene,
            &self.meshes,
            origin,
            now,
            self.settings.overlay,
        );
        self.scene_build_times.push(build_start.elapsed());

        // UI
        let raw_input = self.egui_state.take_egui_input(&self.window);
        let ctx = self.egui_ctx.clone();
        let tick_times = self.sim.tick_times();
        let mut asked = crate::menu::Asked::default();
        let mut output = ctx.run_ui(raw_input, |ui| {
            asked = crate::menu::draw(ui.ctx(), &mut self.screen, &mut self.game, None);
            perf_window(
                ui.ctx(),
                &PerfInfo {
                    frame_times: &self.frame_times,
                    tick_times: &tick_times,
                    tick_rate_hz: TICK_RATE_HZ,
                    tick: published.tick,
                    adapter: &self.adapter_label,
                },
            );
            self.sandbox_window(ui.ctx(), &published.current);
            self.physics.window(ui.ctx(), &mut self.settings.overlay);
            self.circuit.window(ui.ctx());
            self.drive.window(ui.ctx());
            self.lab.window(ui.ctx());
            self.water.window(ui.ctx());
            self.controls.window(ui.ctx());
            self.powerhouse.window(ui.ctx());
            self.profiler.set_gpu(self.renderer.gpu_times());
            self.profiler.window(ui.ctx(), None);
            if let Some(heatmap) = self.settings.overlay.heatmap() {
                let (title, unit) = self.settings.overlay.label();
                heatmap_legend(ui.ctx(), &heatmap, title, unit);
            }
        });
        self.menu_asked(asked);
        self.egui_state
            .handle_platform_output(&self.window, output.platform_output);
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);

        let heatmap = self.settings.overlay.heatmap();
        self.renderer.render(Frame {
            camera: &self.camera,
            scene: &self.scene,
            terrain: &[],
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
        });
    }
}

/// m5: occluded blocks the frame and re-bases the clock.
pub(crate) fn occluded_tick(last: &mut Instant, occluded: bool) -> bool {
    let _ = occluded.then(|| *last = Instant::now());
    occluded
}
/// m4: steps the demo benches once, only in the demo.
pub(crate) fn step_demo_benches(planet: bool, system: bool, dt: f64, mut step: impl FnMut(f64)) {
    if !planet && !system {
        step(dt);
    }
}
#[cfg(test)]
#[path = "audit_fix_tests.rs"]
mod audit_fix_tests;
