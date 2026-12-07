//! Physical close-up wood carving simulation (G3.1 Stage 2, ADR-0045): clamp a sawn wooden slab
//! scribed with a [`CarvePattern`], saw off corners, pare tooth gullets with a chisel, and bore
//! the centre axle hole with a hand auger. Your actual cut path shapes the final extruded 3D mesh.

pub use crate::carve_pattern::{CarvePattern, PartKind};
use creeer_math::det;
use std::f64::consts::TAU;

/// Angular resolution around 360° for the wooden workpiece boundary (`1.875°` per bin).
pub const BINS: usize = 192;

/// Real geometric accuracy and mechanical quality computed from your actual manual cuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarveMetrics {
    /// Percentage of initial waste wood still remaining outside the ink outline (`0..=100`).
    pub waste_pct: f64,
    /// Average unintended over-cut inside the ink outline (mm).
    pub overcut_mm: f64,
    /// RMS radial error against the scribed ink pattern (mm).
    pub rms_error_mm: f64,
    /// Centre-of-mass eccentricity caused by uneven carving (mm).
    pub imbalance_mm: f64,
    /// Resulting mechanical meshing/running efficiency (`0.70..=0.98`).
    pub efficiency: f64,
    /// Whether the centre axle bore is drilled through.
    pub bore_done: bool,
    /// Ready to unclamp and slip onto a shaft.
    pub ready: bool,
}

/// Live wooden slab clamped in the close-up carving jig with a scribed paper pattern.
#[derive(Clone, Debug)]
pub struct CarveWorkpiece {
    pub pattern: CarvePattern,
    /// Half-width of the raw square sawn wooden blank (m).
    pub blank_half: f64,
    /// Current actual wooden silhouette radius at each of the `BINS` angles (m).
    pub wood_r: Vec<f64>,
    /// Target scribed ink outline radius at each of the `BINS` angles (m).
    pub target_r: Vec<f64>,
    /// Initial total excess waste radius sum (for `waste_pct`).
    initial_waste: f64,
    /// Auger bore progress (`0.0..=1.0`).
    pub bore_progress: f64,
    pub saw_cuts: usize,
    pub chisel_strokes: usize,
}

impl CarveWorkpiece {
    /// Clamps a fresh square sawn wooden blank large enough for `pattern` onto the jig.
    pub fn from_pattern(pattern: CarvePattern) -> Self {
        let outer = pattern.outer_radius().max(0.08);
        let blank_half = outer * 1.14;
        let contour = pattern.full_contour();
        let mut wood_r = Vec::with_capacity(BINS);
        let mut target_r = Vec::with_capacity(BINS);
        let mut initial_waste = 0.0;
        for i in 0..BINS {
            let theta = bin_angle(i);
            let (s, c) = det::sin_cos(theta);
            let sq_r = blank_half / c.abs().max(s.abs()).max(1e-6);
            let tgt = ray_polygon_radius(&contour, c, s).unwrap_or(pattern.pitch_radius);
            wood_r.push(sq_r);
            target_r.push(tgt);
            initial_waste += (sq_r - tgt).max(0.0);
        }
        Self {
            pattern,
            blank_half,
            wood_r,
            target_r,
            initial_waste: initial_waste.max(1e-6),
            bore_progress: 0.0,
            saw_cuts: 0,
            chisel_strokes: 0,
        }
    }

    /// Slices the wooden blank cleanly along straight saw line `a -> b`, removing all wood on the
    /// far side of the line from the hub `(0, 0)`. Returns removed area (`m²`).
    pub fn apply_saw_cut(&mut self, a: [f64; 2], b: [f64; 2]) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = det::hypot(dx, dy);
        if len < 0.015 {
            return 0.0;
        }
        let (mut nx, mut ny) = (-dy / len, dx / len);
        let mut dist_line = nx * a[0] + ny * a[1];
        if dist_line < 0.0 {
            nx = -nx;
            ny = -ny;
            dist_line = -dist_line;
        }
        let min_keep = self.pattern.bore_radius * 1.18;
        if dist_line < min_keep {
            return 0.0;
        }
        let mut removed = 0.0;
        #[allow(clippy::cast_precision_loss)]
        let dtheta = TAU / (BINS as f64);
        for i in 0..BINS {
            let (s, c) = det::sin_cos(bin_angle(i));
            let denom = c * nx + s * ny;
            if denom <= 1e-4 {
                continue;
            }
            let r_cut = (dist_line / denom).max(min_keep);
            if r_cut < self.wood_r[i] {
                let old = self.wood_r[i];
                self.wood_r[i] = r_cut;
                removed += 0.5 * (old * old - r_cut * r_cut) * dtheta;
            }
        }
        if removed > 1e-7 {
            self.saw_cuts += 1;
        }
        removed
    }

    /// Pares away wood along a manual chisel stroke from `from` to `to` with blade width `width`
    /// (m). Each pass takes a realistic limited bite (`max_bite`), requiring deliberate strokes.
    pub fn apply_chisel_stroke(&mut self, from: [f64; 2], to: [f64; 2], width: f64) -> f64 {
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let seg_len = det::hypot(dx, dy);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let samples = ((seg_len / 0.004).ceil() as usize).clamp(1, 32);
        let min_keep = self.pattern.bore_radius * 1.14;
        let max_bite = 0.014;
        let mut removed = 0.0;
        #[allow(clippy::cast_precision_loss)]
        let dtheta = TAU / (BINS as f64);
        for s_idx in 0..=samples {
            #[allow(clippy::cast_precision_loss)]
            let t = (s_idx as f64) / (samples as f64);
            let px = from[0] + dx * t;
            let py = from[1] + dy * t;
            let pr = det::hypot(px, py);
            if pr < min_keep {
                continue;
            }
            let pa = det::atan2(py, px).rem_euclid(TAU);
            let half_ang = (0.5 * width / pr.max(0.03)).clamp(dtheta * 0.55, 0.22);
            for i in 0..BINS {
                let a = bin_angle(i);
                let diff = angular_diff(a, pa);
                if diff <= half_ang {
                    // Straight chisel cutting edge tangent at (px, py) rises as 1 / cos(diff).
                    let edge_r = (pr / det::cos(diff).max(0.5)).max(min_keep);
                    if self.wood_r[i] > edge_r {
                        let falloff = 1.0 - 0.35 * (diff / half_ang);
                        let next = (self.wood_r[i] - max_bite * falloff).max(edge_r);
                        if next < self.wood_r[i] {
                            let old = self.wood_r[i];
                            self.wood_r[i] = next;
                            removed += 0.5 * (old * old - next * next) * dtheta;
                        }
                    }
                }
            }
        }
        if removed > 1e-8 {
            self.chisel_strokes += 1;
        }
        removed
    }

    /// Advances manual hand-auger boring at the centre mark (`dt` seconds of steady turning).
    pub fn apply_auger(&mut self, dt: f64) -> bool {
        if dt <= 0.0 || self.bore_progress >= 1.0 {
            return false;
        }
        self.bore_progress = (self.bore_progress + dt * 0.22).min(1.0);
        true
    }

    /// Evaluates real cut precision, remaining waste, balance eccentricity, and meshing efficiency.
    pub fn metrics(&self) -> CarveMetrics {
        let (mut rem_waste, mut overcut, mut sq_err) = (0.0, 0.0, 0.0);
        let (mut mx, mut my, mut area) = (0.0, 0.0, 0.0);
        #[allow(clippy::cast_precision_loss)]
        let dtheta = TAU / (BINS as f64);
        for i in 0..BINS {
            let w = self.wood_r[i];
            let t = self.target_r[i];
            let err = w - t;
            if err > 0.0 {
                rem_waste += err;
            } else {
                overcut += -err;
            }
            sq_err += err * err;
            let (s, c) = det::sin_cos(bin_angle(i));
            area += 0.5 * w * w * dtheta;
            mx += (w * w * w / 3.0) * c * dtheta;
            my += (w * w * w / 3.0) * s * dtheta;
        }
        #[allow(clippy::cast_precision_loss)]
        let nf = BINS as f64;
        let waste_pct = (rem_waste / self.initial_waste * 100.0).clamp(0.0, 100.0);
        let overcut_mm = (overcut / nf) * 1000.0;
        let rms_error_mm = (sq_err / nf).sqrt() * 1000.0;
        let imbalance_mm = if area > 1e-6 {
            det::hypot(mx / area, my / area) * 1000.0
        } else {
            0.0
        };
        let penalty = (rms_error_mm * 0.014 + imbalance_mm * 0.012).clamp(0.0, 0.28);
        let efficiency = (0.98 - penalty).clamp(0.70, 0.98);
        let bore_done = self.bore_progress >= 0.99;
        CarveMetrics {
            waste_pct,
            overcut_mm,
            rms_error_mm,
            imbalance_mm,
            efficiency,
            bore_done,
            ready: bore_done && waste_pct <= 14.0,
        }
    }

    /// Exports the ACTUAL carved wooden silhouette (with every real saw flat and chisel cut)
    /// as a CCW 2D polygon ready for `creeer_render::extrude::extrude_polygon`.
    #[allow(clippy::cast_possible_truncation)]
    pub fn carved_contour_f32(&self) -> Vec<[f32; 2]> {
        (0..BINS)
            .map(|i| {
                let (s, c) = det::sin_cos(bin_angle(i));
                let r = self.wood_r[i];
                [(r * c) as f32, (r * s) as f32]
            })
            .collect()
    }
}

pub fn bin_angle(i: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let f = (i as f64) / (BINS as f64);
    f * TAU
}

fn angular_diff(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

fn ray_polygon_radius(poly: &[[f64; 2]], dx: f64, dy: f64) -> Option<f64> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    let mut best: Option<f64> = None;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let denom = dx * ey - dy * ex;
        if denom.abs() < 1e-10 {
            continue;
        }
        let t = (a[0] * ey - a[1] * ex) / denom;
        let u = (a[0] * dy - a[1] * dx) / denom;
        if t > 0.0 && (-1e-6..=1.0 + 1e-6).contains(&u) {
            best = Some(best.map_or(t, |cur| cur.min(t)));
        }
    }
    best
}

#[cfg(test)]
#[path = "carve_tests.rs"]
mod tests;
