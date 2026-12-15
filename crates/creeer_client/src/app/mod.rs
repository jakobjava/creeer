//! The interactive tech sandbox: window, input, simulation thread and UI.

use super::*;

mod content_reload;
mod input;
pub(crate) mod menu;
mod planet;
mod planet_act;
mod sandbox_ui;
pub(crate) mod system;

#[derive(Default)]
pub(crate) struct App {
    running: Option<Running>,
    pub(crate) error: Option<String>,
    pub(crate) start: Start,
}
pub(crate) use planet::Start;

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
    window: Arc<Window>,
    renderer: Renderer,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    sim: SimThread<OrbitSandbox>,
    physics: physics_view::PhysicsView,
    /// F6's benches: circuits (F6.3), drivetrains (F6.4), the chemistry lab (F6.5), pipes
    /// (F6.6), the control panel (F6.7) and the powerhouse (F6.8).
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
    /// The player's settings (G2.11 A3: `settings.rs`) and their file; the menu, debug view and
    /// kit shown (`menu.rs`); the mouse captured to look (walking); the menu asked to quit.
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
        if let Some(app) = &self.running {
            if app.quit {
                event_loop.exit();
            }
            app.window.request_redraw();
        }
    }
}

impl Running {
    fn new(event_loop: &ActiveEventLoop) -> Result<Self, String> {
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Creëer — tech sandbox")
                        .with_inner_size(LogicalSize::new(1600.0, 900.0)),
                )
                .map_err(|e| format!("create window: {e}"))?,
        );
        let size = window.inner_size();
        let settings = Settings {
            vsync: true,
            tick_delay_ms: 0.0,
            far_origin: false,
            factory: true,
            sun_elevation: DEFAULT_SUN_ELEVATION,
            shadows: ShadowQuality::default(),
            overlay: Overlay::Off,
        };
        let mut renderer = pollster::block_on(Renderer::new(
            Box::new(event_loop.owned_display_handle()),
            Arc::clone(&window),
            (size.width, size.height),
            settings.vsync,
        ))
        .map_err(|e| e.to_string())?;
        let info = renderer.adapter_info();
        let adapter_label = format!("{} ({:?})", info.name, info.backend);
        let meshes = DemoMeshes::register_for(&mut renderer);
        let people = crate::people::People::register(&mut renderer);
        let people = people
            .inspect_err(|e| eprintln!("no people drawn: {e}"))
            .ok();

        let egui_ctx = egui::Context::default();
        creeer_ui::theme::apply(&egui_ctx);
        #[allow(clippy::cast_possible_truncation)] // DPI scale factors are small (1.0–4.0)
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );

        let camera = demo::camera_preset("overview", DVec3::ZERO).expect("preset exists");
        let now = Instant::now();
        let game_file = crate::settings::path();
        let game = (game_file.as_deref()).map(crate::settings::GameSettings::load);
        Ok(Self {
            window,
            renderer,
            egui_ctx,
            egui_state,
            sim: SimThread::spawn(OrbitSandbox::demo(), TICK_RATE_HZ),
            physics: physics_view::PhysicsView::new(TICK_RATE_HZ),
            circuit: crate::circuit_bench::CircuitBench::new(),
            drive: crate::drive_bench::DriveBench::new(),
            lab: crate::lab::Lab::new(),
            water: crate::water_bench::WaterBench::new(),
            controls: crate::control_panel::ControlPanel::new(),
            powerhouse: crate::powerhouse_panel::PowerhousePanel::new(),
            profiler: crate::profiler_ui::ProfilerWindow::default(),
            planet: None,
            system: None,
            people,
            meshes,
            scene: Scene::default(),
            lines: DebugLines::default(),
            lighting: Lighting::default(),
            lighting_key: None,
            camera,
            fly: FlyCamera::default(),
            looking: false,
            occluded: false,
            frame_times: TimingStats::new(300),
            scene_build_times: TimingStats::new(300),
            sim_speed: RateMeter::new(Duration::from_secs(1)),
            started: now,
            last_frame: now,
            settings,
            game: game.unwrap_or_default(),
            game_file,
            screen: crate::menu::Screen::default(),
            captured: false,
            quit: false,
            adapter_label,
            watcher: crate::content::watcher(),
            content: content_reload::ContentStatus::default(),
        })
    }

    fn frame(&mut self) {
        // m5: occluded/minimized, no frame is built at all (the surface is
        // never presented); the loop still wakes, and occluded_tick re-bases
        // the clock each wake so un-occluding passes no hidden span as dt.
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

/// m5 round 1: occluded blocks the frame and re-bases the clock, so the
/// hidden span never lands as one dt on un-occluding. Returns blocked.
pub(crate) fn occluded_tick(last: &mut Instant, occluded: bool) -> bool {
    let _ = occluded.then(|| *last = Instant::now());
    occluded
}
/// m4 round 1: steps the demo benches once, only in the demo (never unseen).
pub(crate) fn step_demo_benches(planet: bool, system: bool, dt: f64, mut step: impl FnMut(f64)) {
    if !planet && !system {
        step(dt);
    }
}
#[cfg(test)]
#[path = "audit_fix_tests.rs"]
mod audit_fix_tests;
