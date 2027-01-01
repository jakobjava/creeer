//! The tech demo's Sandbox window.

use super::*;
use creeer_render::renderer::AoQuality;

impl Running {
    pub(super) fn sandbox_window(&mut self, ctx: &egui::Context, snapshot: &SandboxSnapshot) {
        egui::Window::new("Sandbox")
            .default_pos([12.0, 330.0])
            .resizable(false)
            .show(ctx, |ui| {
                // The game itself (ADR-0170: also `--from-nothing`).
                if ui.button("Begin with nothing ▸").clicked()
                    && let Err(e) = self.enter_nothing(false)
                {
                    eprintln!("could not begin: {e}");
                }
                if ui.button("Planet sandbox (F3) ▸").clicked() {
                    self.enter_planet();
                }
                // The bridge to build and break (G2.11: also `--bridge`).
                if ui.button("Bridge site (creative) ▸").clicked()
                    && let Err(e) = self.enter_bridge()
                {
                    eprintln!("could not make the bridge site: {e}");
                }
                if ui.button("Solar system sandbox (F4) ▸").clicked() {
                    self.enter_system();
                }
                if ui.button("Profiler (F9)").clicked() {
                    self.profiler.toggle();
                }
                self.content_line(ui);
                if ui.checkbox(&mut self.settings.vsync, "VSync").changed() {
                    self.renderer.set_vsync(self.settings.vsync);
                }
                ui.checkbox(&mut self.settings.factory, "Factory (10,000 parts)");
                ui.horizontal(|ui| {
                    ui.label("Overlay:");
                    for (overlay, name) in [
                        (Overlay::Off, "off"),
                        (Overlay::Temperature, "temperature"),
                        (Overlay::AxialStress, "axial stress"),
                    ] {
                        ui.radio_value(&mut self.settings.overlay, overlay, name);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Shadows:");
                    let before = self.settings.shadows;
                    for (quality, name) in [
                        (ShadowQuality::Low, "low"),
                        (ShadowQuality::Medium, "medium"),
                        (ShadowQuality::High, "high"),
                    ] {
                        ui.radio_value(&mut self.settings.shadows, quality, name);
                    }
                    if self.settings.shadows != before {
                        self.renderer.set_shadow_quality(self.settings.shadows);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Ambient occlusion:");
                    let mut ao = self.renderer.ao_settings();
                    for (quality, name) in [
                        (AoQuality::Off, "off"),
                        (AoQuality::Low, "low"),
                        (AoQuality::Medium, "medium"),
                        (AoQuality::High, "high"),
                    ] {
                        ui.radio_value(&mut ao.quality, quality, name);
                    }
                    // Only a change makes new textures.
                    self.renderer.set_ao(ao);
                });
                ui.add(
                    egui::Slider::new(&mut self.settings.sun_elevation, -12.0..=90.0)
                        .text("sun elevation (°)"),
                );
                let stats = self.renderer.stats();
                let build_ms = self.scene_build_times.percentile_ms(50.0).unwrap_or(0.0);
                ui.label(format!(
                    "drawn {} · culled {} · {} draw calls · scene build {build_ms:.2} ms",
                    stats.instances_drawn, stats.instances_culled, stats.draw_calls
                ));
                ui.separator();
                let delay = ui.add(
                    egui::Slider::new(&mut self.settings.tick_delay_ms, 0.0..=40.0)
                        .text("extra tick time (ms)"),
                );
                if delay.changed() {
                    self.sim.set_extra_tick_delay(Duration::from_secs_f32(
                        self.settings.tick_delay_ms / 1000.0,
                    ));
                }
                let far = ui.checkbox(
                    &mut self.settings.far_origin,
                    "Move scene 500 km from the origin",
                );
                if far.changed() {
                    // Shift the camera with the scene so the view stays identical.
                    let shift = if self.settings.far_origin {
                        FAR_ORIGIN
                    } else {
                        -FAR_ORIGIN
                    };
                    self.camera.position += shift;
                }
                ui.separator();
                ui.label(format!("simulated time: {:.1} s", snapshot.time));
                let speed = self
                    .sim_speed
                    .rate()
                    .map_or_else(|| "-".to_owned(), |r| format!("{r:.2}"));
                ui.label(format!("simulation speed: {speed}x real time"));
                ui.label(format!(
                    "orbital energy drift: {:+.2e} (leapfrog, should stay tiny)",
                    snapshot.energy_drift
                ));
                let p = self.camera.position;
                ui.label(format!("camera: ({:.3}, {:.3}, {:.3}) m", p.x, p.y, p.z));
                ui.label(format!("fly speed: {:.1} m/s", self.fly.speed));
                ui.separator();
                ui.label("Right mouse: look · WASD: move · Space/Ctrl: up/down");
                ui.label("Shift: ×10 speed · Mouse wheel: change speed");
            });
    }
}

impl Running {
    /// Where the sandbox sits: at the origin, or far from it (the precision switch).
    pub(super) fn scene_origin(&self) -> DVec3 {
        if self.settings.far_origin {
            FAR_ORIGIN
        } else {
            DVec3::ZERO
        }
    }

    /// Recomputes object lighting from the atmosphere when the camera height or the sun has
    /// changed noticeably (the hemisphere integration is too costly to repeat every frame).
    pub(super) fn update_lighting(&mut self, sky: &creeer_render::Sky) {
        let (height, _) = sky.height_and_up(self.camera.position);
        let sun = self.settings.sun_elevation;
        let stale = self.lighting_key.is_none_or(|(h, s)| {
            (height - h).abs() > (0.02 * h.abs()).max(1.0) || (sun - s).abs() > 0.05
        });
        if stale {
            self.lighting = sky.lighting(
                self.camera.position,
                crate::demo::sun_direction(sun),
                &creeer_render::Lighting::default(),
            );
            self.lighting_key = Some((height, sun));
        }
    }

    /// Mouse look: hide and capture the cursor while the right button is held.
    pub(super) fn set_looking(&mut self, looking: bool) {
        if self.looking == looking {
            return;
        }
        self.looking = looking;
        if looking {
            // Not every platform supports both grab modes; fall back gracefully.
            let _ = self
                .window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.window.set_cursor_visible(!looking);
    }
}
