//! The solar-system sandbox mode of the app (F4): enter, leave, input and a frame.

use super::*;
use crate::bindings::Action;
use crate::system_cmd::Command;
use crate::system_frame;
use crate::system_ui::{self, Request, WARPS};
use crate::system_view::SystemView;

/// Generates the default system and builds its universe.
pub fn load_universe() -> Result<creeer_sim::Universe, String> {
    let data = crate::content::data();
    let system = creeer_orbit::generate::generate_file(&data, "systems/default.ron")
        .map_err(|e| e.to_string())?;
    Ok(creeer_sim::Universe::new(
        system,
        data,
        1.0 / f64::from(TICK_RATE_HZ),
    ))
}

impl Running {
    /// Opens the solar-system sandbox, the camera above home.
    pub(super) fn enter_system(&mut self) {
        match load_universe() {
            Ok(universe) => {
                let radius = universe.bodies.ephemeris.bodies()[universe.home].radius;
                let view = SystemView::new(universe, TICK_RATE_HZ);
                let up = DVec3::new(0.3, 0.9, 0.2).normalize();
                self.camera = crate::planet_view::place(up * (radius + 3000.0), up.cross(DVec3::X));
                self.system = Some(view);
                self.lighting_key = None;
            }
            Err(e) => eprintln!("could not create the solar system: {e}"),
        }
    }

    fn leave_system(&mut self) {
        self.system = None;
        self.camera = demo::camera_preset("overview", self.scene_origin()).expect("preset exists");
        self.lighting_key = None;
    }

    /// An action of the solar-system sandbox (the controls' table); whether it was one.
    pub(super) fn system_act(&mut self, action: Action) -> bool {
        let Some(view) = &mut self.system else {
            return false;
        };
        let warp = view.snapshot().current.requested_warp;
        match action {
            Action::Map => view.map = !view.map,
            Action::WarpUp => {
                if let Some(&w) = WARPS.iter().find(|&&w| w > warp) {
                    view.send(Command::Warp(w));
                }
            }
            Action::WarpDown => {
                if let Some(&w) = WARPS.iter().rev().find(|&&w| w < warp) {
                    view.send(Command::Warp(w));
                }
            }
            Action::Engine => {
                view.engine.on = !view.engine.on;
                view.send(Command::Engine(view.engine));
            }
            _ => return false,
        }
        true
    }

    /// One frame of the solar-system sandbox.
    pub(super) fn system_frame(&mut self, now: Instant, dt: Duration) {
        let Some(view) = &mut self.system else {
            return;
        };
        let published = view.snapshot();
        let s = Arc::clone(&published.current);
        let alpha = published.alpha(now);
        if !view.map {
            view.update_camera(&mut self.camera, &s);
            // Fly at a speed set by the height above the nearest surface.
            let near = system_frame::nearest_surface(&s, self.camera.position);
            let height = near.map_or(1e3, |(_, h)| h);
            let base = self.fly.speed;
            self.fly.speed = base * height.max(2.0) / 10.0;
            let before = self.camera.position;
            self.fly.update(&mut self.camera, dt.as_secs_f64());
            self.fly.speed = base;
            if view.follow.is_some() {
                // Following: the mouse turns the view, the ship sets the position.
                self.camera.position = before;
            } else {
                view.send(Command::FocusPoint(self.camera.position));
            }
            if let Some((centre, _)) = near {
                self.camera
                    .level_to((self.camera.position - centre).normalize());
            }
        }
        let built = system_frame::build(
            view,
            &mut self.renderer,
            (&mut self.scene, &mut self.lines, &self.meshes),
            &self.camera,
            &published,
            alpha,
        );
        // Lighting: the sun where the star is; the sky's colours near home.
        if let Some(sky) = &built.sky {
            let (height, up) = sky.height_and_up(built.camera.position);
            let elevation = creeer_math::det::asin(up.dot(built.sun).clamp(-1.0, 1.0)).to_degrees();
            let stale = self.lighting_key.is_none_or(|(h, e)| {
                (height - h).abs() > (0.02 * h.abs()).max(1.0) || (elevation - e).abs() > 0.2
            });
            if stale {
                self.lighting =
                    sky.lighting(built.camera.position, built.sun, &Lighting::default());
                self.lighting_key = Some((height, elevation));
            }
            self.lighting.up = up;
        } else {
            self.lighting = system_frame::space_lighting();
            self.lighting_key = None;
        }
        self.lighting.sun_direction = built.sun;

        let raw_input = self.egui_state.take_egui_input(&self.window);
        let ctx = self.egui_ctx.clone();
        let tick_times = view.sim.tick_times();
        let mut request = Request::None;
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
            request = system_ui::window(ui.ctx(), view, &s, &built.camera);
            self.profiler.set_gpu(self.renderer.gpu_times());
            self.profiler.window(ui.ctx(), None);
            if view.map {
                system_ui::paint_labels(ui.ctx(), &built.camera, &built.labels);
            }
        });
        self.egui_state
            .handle_platform_output(&self.window, output.platform_output);
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        let (draw, frames): (&[(u64, u8)], &[creeer_render::TerrainFrame]) = if view.map {
            (&[], &[])
        } else {
            (&view.draw, &view.terrain_frames)
        };
        self.renderer.render(Frame {
            camera: &built.camera,
            scene: &self.scene,
            terrain: draw,
            terrain_frames: frames,
            lighting: &self.lighting,
            sky: built.sky.as_ref(),
            heatmap: None,
            lines: &self.lines,
            overlay: Some(OverlayFrame {
                primitives: &primitives,
                textures_delta: &mut output.textures_delta,
                pixels_per_point: output.pixels_per_point,
            }),
            clear_color: BACKGROUND,
        });
        if request == Request::Leave {
            self.leave_system();
        }
        self.menu_asked(asked);
    }

    /// Mouse motion on the map turns its camera.
    pub(super) fn system_mouse(&mut self, dx: f64, dy: f64) -> bool {
        let Some(view) = &mut self.system else {
            return false;
        };
        if !view.map {
            return false;
        }
        view.map_camera.yaw -= dx * 0.005;
        view.map_camera.pitch = (view.map_camera.pitch + dy * 0.005).clamp(-1.5, 1.5);
        true
    }

    /// The wheel zooms the map.
    pub(super) fn system_scroll(&mut self, notches: f64) -> bool {
        let Some(view) = &mut self.system else {
            return false;
        };
        if !view.map {
            if let Some(offset) = &mut view.follow {
                *offset = zoom_offset(*offset, creeer_math::det::pow(0.85, notches));
                return true;
            }
            return false;
        }
        view.map_camera.distance = zoom_clamped(
            view.map_camera.distance,
            creeer_math::det::pow(0.8, notches),
            MAP_MIN_DISTANCE,
            MAP_MAX_DISTANCE,
        );
        true
    }
}

/// m8: map distance bounds (m): from beside the origin to past the system's
/// far bodies; inside them the wheel always lands finite, in range.
pub(crate) const MAP_MIN_DISTANCE: f64 = 1.0;
pub(crate) const MAP_MAX_DISTANCE: f64 = 1.0e12;
/// m8: the follow offset's length bounds (m), the FlyCamera scroll bounds.
pub(crate) const FOLLOW_MIN: f64 = 0.1;
pub(crate) const FOLLOW_MAX: f64 = 1.0e6;

/// `value` zoomed by `factor`, clamped finite into `min..=max` (an extreme
/// factor lands on the nearer bound, never 0, infinity or NaN).
pub(crate) fn zoom_clamped(value: f64, factor: f64, min: f64, max: f64) -> f64 {
    let next = value * factor;
    if next.is_finite() {
        next.clamp(min, max)
    } else if factor > 1.0 {
        max
    } else {
        min
    }
}

/// A follow offset zoomed by `factor`: its length clamped to the fly bounds,
/// its direction kept; a spent (zero/non-finite) offset returns at the
/// nearest length along +X rather than vanishing.
pub(crate) fn zoom_offset(
    offset: creeer_math::glam::DVec3,
    factor: f64,
) -> creeer_math::glam::DVec3 {
    use creeer_math::glam::DVec3;
    let next = offset * factor;
    let len = next.length();
    if len.is_finite() && len > 0.0 {
        next * (len.clamp(FOLLOW_MIN, FOLLOW_MAX) / len)
    } else if factor >= 1.0 {
        DVec3::X * FOLLOW_MAX
    } else {
        DVec3::X * FOLLOW_MIN
    }
}

#[cfg(test)]
mod zoom_tests {
    use super::{
        FOLLOW_MAX, FOLLOW_MIN, MAP_MAX_DISTANCE, MAP_MIN_DISTANCE, zoom_clamped, zoom_offset,
    };
    use creeer_math::glam::DVec3;

    /// m8 (audit-client): extreme scroll both ways stays finite and in range.
    #[test]
    fn map_zoom_stays_finite_and_in_range() {
        let mut distance = 3.0e7;
        for _ in 0..100 {
            distance = zoom_clamped(
                distance,
                creeer_math::det::pow(0.8, -100.0),
                MAP_MIN_DISTANCE,
                MAP_MAX_DISTANCE,
            );
            assert!(distance.is_finite());
            assert!((MAP_MIN_DISTANCE..=MAP_MAX_DISTANCE).contains(&distance));
        }
        for _ in 0..100 {
            distance = zoom_clamped(
                distance,
                creeer_math::det::pow(0.8, 100.0),
                MAP_MIN_DISTANCE,
                MAP_MAX_DISTANCE,
            );
            assert!(distance.is_finite());
            assert!((MAP_MIN_DISTANCE..=MAP_MAX_DISTANCE).contains(&distance));
        }
        assert_eq!(distance, MAP_MIN_DISTANCE, "zoomed to the near bound");
        let mut offset = DVec3::new(3.0, 4.0, 0.0);
        for _ in 0..100 {
            offset = zoom_offset(offset, creeer_math::det::pow(0.85, -200.0));
            assert!(offset.is_finite());
            assert!((FOLLOW_MIN..=FOLLOW_MAX).contains(&offset.length()));
        }
        for _ in 0..100 {
            offset = zoom_offset(offset, creeer_math::det::pow(0.85, 200.0));
            assert!(offset.is_finite());
            assert!((FOLLOW_MIN..=FOLLOW_MAX).contains(&offset.length()));
        }
        assert!(
            (offset.length() - FOLLOW_MIN).abs() < 1e-12,
            "at the near bound: {}",
            offset.length()
        );
    }
}
