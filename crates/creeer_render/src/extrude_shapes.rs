//! Built-in 2D mechanical contours and revolved solids built on [`crate::extrude`]:
//! spur gears, raked circular saw blades, snail drop-cams, and grooved belt pulleys.

use crate::extrude::revolve_profile;
use crate::mesh::MeshData;
use std::f32::consts::{PI, TAU};

/// Generates a crisp trapezoidal/involute-style spur gear 2D contour (CCW) with `teeth` teeth
/// around `pitch_radius` (m). Two gears at centre distance `r_a + r_b` interlock cleanly.
pub fn spur_gear_contour(pitch_radius: f32, teeth: u16) -> Vec<[f32; 2]> {
    let n = usize::from(teeth.clamp(6, 64));
    #[allow(clippy::cast_precision_loss)]
    let nf = n as f32;
    let module = (2.0 * pitch_radius / nf).clamp(0.004, 0.045);
    let r_tip = pitch_radius + 0.85 * module;
    let r_root = (pitch_radius - 1.05 * module).max(pitch_radius * 0.50);
    let step = TAU / nf;
    let mut pts = Vec::with_capacity(n * 4);
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let base = (k as f32) * step;
        for (r, off) in [
            (r_root, -0.34 * step),
            (r_tip, -0.15 * step),
            (r_tip, 0.15 * step),
            (r_root, 0.34 * step),
        ] {
            let (s, c) = (base + off).sin_cos();
            pts.push([r * c, r * s]);
        }
    }
    pts
}

/// Generates an asymmetric raked circular saw blade 2D contour (CCW).
pub fn saw_blade_contour(radius: f32, teeth: u16) -> Vec<[f32; 2]> {
    let n = usize::from(teeth.clamp(12, 64));
    #[allow(clippy::cast_precision_loss)]
    let nf = n as f32;
    let step = TAU / nf;
    let r_gullet = radius * 0.86;
    let r_back = radius * 0.93;
    let mut pts = Vec::with_capacity(n * 3);
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let base = (k as f32) * step;
        for (r, off) in [
            (r_gullet, 0.0),
            (radius, 0.12 * step),
            (r_back, 0.58 * step),
        ] {
            let (s, c) = (base + off).sin_cos();
            pts.push([r * c, r * s]);
        }
    }
    pts
}

/// Generates a snail-shaped eccentric drop-cam 2D contour (CCW) matching `work::cam_phase`.
pub fn cam_lobe_contour(base_radius: f32, lift_radius: f32, segments: u32) -> Vec<[f32; 2]> {
    let segs = segments.clamp(16, 72);
    let mut pts = Vec::with_capacity(segs as usize);
    const DROP_AT: f32 = 0.82;
    for k in 0..segs {
        #[allow(clippy::cast_precision_loss)]
        let phase = (k as f32) / (segs as f32);
        let theta = phase * TAU;
        let lift = if phase < DROP_AT {
            let u = phase / DROP_AT;
            0.5 * (1.0 - (PI * u).cos())
        } else {
            0.0
        };
        let r = base_radius + lift * lift_radius;
        let (s, c) = theta.sin_cos();
        pts.push([r * c, r * s]);
    }
    pts
}

/// Builds a lathed/revolved solid grooved pulley around `+Y` with rim flanges, belt groove, and
/// central axle bore.
pub fn grooved_pulley(radius: f32, width: f32, bore: f32, segments: u32) -> MeshData {
    let segs = segments.clamp(12, 64);
    let hw = 0.5 * width;
    let rim_r = radius * 1.06;
    let groove_r = radius * 0.92;
    let web_r = (radius * 0.72).max(bore + 0.015);
    let hub_r = (bore * 1.7).min(web_r - 0.004).max(bore + 0.008);
    let hub_hw = hw * 1.15;
    let web_hw = hw * 0.38;
    let flange_t = (width * 0.18).clamp(0.007, 0.018);

    let profile = [
        [bore, -hub_hw],
        [hub_r, -hub_hw],
        [hub_r, -web_hw],
        [web_r, -web_hw],
        [web_r, -hw],
        [rim_r, -hw],
        [rim_r, -hw + flange_t],
        [groove_r, -hw + flange_t * 1.35],
        [groove_r, hw - flange_t * 1.35],
        [rim_r, hw - flange_t],
        [rim_r, hw],
        [web_r, hw],
        [web_r, web_hw],
        [hub_r, web_hw],
        [hub_r, hub_hw],
        [bore, hub_hw],
    ];
    revolve_profile(&profile, segs)
}
