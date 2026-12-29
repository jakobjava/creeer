//! The app made ready: its window, renderer and demo, before anything is played.

use super::*;

impl Running {
    pub(super) fn new(event_loop: &ActiveEventLoop) -> Result<Self, String> {
        let script = super::script::Script::from_args()?;
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Creëer — tech sandbox")
                        .with_visible(script.is_none())
                        .with_inner_size(if script.is_some() {
                            winit::dpi::PhysicalSize::new(1280, 720).into()
                        } else {
                            winit::dpi::Size::from(LogicalSize::new(1600.0, 900.0))
                        }),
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
        // (A scripted player has the settings as shipped, and saves none.)
        let game_file = crate::settings::path().filter(|_| script.is_none());
        let game = (game_file.as_deref()).map(crate::settings::GameSettings::load);
        Ok(Self {
            script,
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
            drag_pacer: drag_stream::DragPacer::default(),
            spark_fx: crate::spark_fx::SparkFx::new(),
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

    /// Joins the dedicated server at `server` as `name`, walking from the start.
    pub(super) fn enter_connected(
        &mut self,
        server: std::net::SocketAddr,
        name: &str,
    ) -> Result<(), String> {
        let mut view = crate::planet_view::PlanetView::connect(server, name)?;
        view.walking = true;
        self.camera = view.orbit_camera();
        self.planet = Some(view);
        self.lighting_key = None;
        Ok(())
    }
}
