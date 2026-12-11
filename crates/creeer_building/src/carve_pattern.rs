//! 2D radial-symmetry part pattern drawn on white paper (`N`) as a draft guide for gear, cam
//! and wheel parts (G3.1 Stage 2, ADR-0045).

use creeer_math::det;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Mechanical function of a drafted & carved 2D part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PartKind {
    #[default]
    Gear,
    Cam,
    Wheel,
}

impl PartKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gear => "Spur Gear",
            Self::Cam => "Drop Cam",
            Self::Wheel => "Pulley / Wheel",
        }
    }
}

/// A 2D closed part pattern drawn on white paper (`N`) using radial `N`-fold symmetry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarvePattern {
    pub name: String,
    pub kind: PartKind,
    /// Radial symmetry fold (`1` = asymmetric cam/bracket, `6..=36` = cogwheel teeth).
    pub symmetry: u16,
    /// Design pitch / nominal radius (m).
    pub pitch_radius: f64,
    /// Central shaft bore radius (m).
    pub bore_radius: f64,
    /// Slab thickness extruded to 3D (m).
    pub thickness: f64,
    /// Vertices inside one canonical sector `θ ∈ [0, TAU / symmetry)` (or full loop if `1`).
    pub sector_points: Vec<[f64; 2]>,
}

impl CarvePattern {
    /// Standard involute-style 1-tooth radial sector for a `teeth`-tooth wooden spur gear.
    pub fn gear_guide(teeth: u16) -> Self {
        let n = teeth.clamp(6, 36);
        let pitch_radius = f64::from(n) * 0.01;
        let bore_radius = (pitch_radius * 0.26).clamp(0.028, 0.070);
        let module = (2.0 * pitch_radius / f64::from(n)).clamp(0.006, 0.040);
        let r_tip = pitch_radius + 0.85 * module;
        let r_root = (pitch_radius - 1.05 * module).max(pitch_radius * 0.52);
        let step = TAU / f64::from(n);
        let pts = [
            (r_root, 0.16 * step),
            (r_tip, 0.35 * step),
            (r_tip, 0.65 * step),
            (r_root, 0.84 * step),
        ]
        .into_iter()
        .map(|(r, a)| {
            let (s, c) = det::sin_cos(a);
            [r * c, r * s]
        })
        .collect();
        Self {
            name: format!("{n}T Wooden Cog"),
            kind: PartKind::Gear,
            symmetry: n,
            pitch_radius,
            bore_radius,
            thickness: 0.052,
            sector_points: pts,
        }
    }

    /// Snail-shaped drop-cam pattern (`symmetry = 1`) for a trip hammer.
    pub fn cam_guide(base_r: f64, lift: f64) -> Self {
        let segs = 32usize;
        let mut pts = Vec::with_capacity(segs);
        for k in 0..segs {
            #[allow(clippy::cast_precision_loss)]
            let phase = (k as f64) / (segs as f64);
            let theta = phase * TAU;
            let l = if phase < 0.82 {
                0.5 * (1.0 - det::cos(PI * (phase / 0.82)))
            } else {
                0.0
            };
            let r = base_r + l * (lift * 0.35).clamp(0.05, 0.16);
            let (s, c) = det::sin_cos(theta);
            pts.push([r * c, r * s]);
        }
        Self {
            name: "Trip Hammer Cam".into(),
            kind: PartKind::Cam,
            symmetry: 1,
            pitch_radius: base_r + 0.18 * lift,
            bore_radius: 0.045,
            thickness: 0.060,
            sector_points: pts,
        }
    }

    /// Round wooden pulley / wheel pattern (`symmetry = 16`).
    pub fn wheel_guide(radius: f64) -> Self {
        let n = 16u16;
        let r = radius.clamp(0.08, 0.42);
        let step = TAU / f64::from(n);
        let (s0, c0) = det::sin_cos(0.25 * step);
        let (s1, c1) = det::sin_cos(0.75 * step);
        Self {
            name: format!("{:.0} cm Wheel", r * 200.0),
            kind: PartKind::Wheel,
            symmetry: n,
            pitch_radius: r,
            bore_radius: (r * 0.25).clamp(0.028, 0.065),
            thickness: 0.065,
            sector_points: vec![[r * c0, r * s0], [r * c1, r * s1]],
        }
    }

    /// Changes the radial fold, re-canonicalising the drawn sector points into the
    /// new fold's sector (`θ ∈ [0, TAU/fold)`, sorted, boundary duplicates merged):
    /// the points are stored canonical for the fold they were drawn at, so changing
    /// the fold without folding them back would replicate a 30° doodle every 10°
    /// (overlapping teeth) or leave 30° gaps chorded across a 60° step.
    pub fn set_symmetry(&mut self, next: u16) {
        let fold = next.clamp(1, 36);
        if fold == self.symmetry {
            return;
        }
        self.symmetry = fold;
        let step = TAU / f64::from(fold);
        let eps = step * 0.04;
        let mut canon: Vec<(f64, [f64; 2])> = Vec::with_capacity(self.sector_points.len());
        for p in &self.sector_points {
            let r = det::hypot(p[0], p[1]);
            if r < 1e-9 {
                continue;
            }
            let a = det::atan2(p[1], p[0]).rem_euclid(step);
            let (s, c) = det::sin_cos(a);
            canon.push((a, [r * c, r * s]));
        }
        canon.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut kept: Vec<(f64, [f64; 2])> = Vec::with_capacity(canon.len());
        for (a, p) in canon {
            // Wrap-aware: the first kept angle near 0 and one near `step` are the
            // same place on the fold, `step - gap` apart around the circle.
            let near_prev = kept.last().is_some_and(|(pa, _)| a - pa < eps);
            let near_wrap = kept
                .first()
                .is_some_and(|(fa, _)| a - fa > step - eps && a.abs() > 0.0);
            if !near_prev && !near_wrap {
                kept.push((a, p));
            }
        }
        self.sector_points = kept.into_iter().map(|(_, p)| p).collect();
        if !self.sector_points.is_empty() {
            #[allow(clippy::cast_precision_loss)]
            let mean_r: f64 = self
                .sector_points
                .iter()
                .map(|p| det::hypot(p[0], p[1]))
                .sum::<f64>()
                / (self.sector_points.len() as f64);
            self.pitch_radius = mean_r.clamp(0.06, 0.45);
        }
    }

    /// Inserts a 2D point drawn anywhere on the paper into the canonical symmetry sector,
    /// sorted by angle so the resulting closed contour never self-intersects.
    pub fn add_radial_point(&mut self, pt: [f64; 2]) {
        let r = det::hypot(pt[0], pt[1]);
        if r < self.bore_radius * 1.12 || r > 0.55 {
            return;
        }
        let fold = self.symmetry.max(1);
        let step = TAU / f64::from(fold);
        let a = det::atan2(pt[1], pt[0]).rem_euclid(step);
        let (s, c) = det::sin_cos(a);
        let canon = [r * c, r * s];
        let eps = step * 0.04;
        // Wrap-aware: a point just past the sector boundary (angle ~0) replaces
        // one just before it (angle ~step) — on the fold they are neighbours,
        // `step - gap` apart around the circle, not a full step apart.
        let near = |p: &[f64; 2]| {
            let diff = (det::atan2(p[1], p[0]).rem_euclid(step) - a).abs();
            diff.min(step - diff) < eps
        };
        if let Some(existing) = self.sector_points.iter_mut().find(|p| near(p)) {
            *existing = canon;
        } else {
            self.sector_points.push(canon);
        }
        self.sector_points.sort_by(|p, q| {
            let ap = det::atan2(p[1], p[0]).rem_euclid(step);
            let aq = det::atan2(q[1], q[0]).rem_euclid(step);
            ap.total_cmp(&aq)
        });
        if !self.sector_points.is_empty() {
            #[allow(clippy::cast_precision_loss)]
            let mean_r: f64 = self
                .sector_points
                .iter()
                .map(|p| det::hypot(p[0], p[1]))
                .sum::<f64>()
                / (self.sector_points.len() as f64);
            self.pitch_radius = mean_r.clamp(0.06, 0.45);
        }
    }

    /// Full closed CCW 2D polygon obtained by replicating `sector_points` `symmetry` times.
    pub fn full_contour(&self) -> Vec<[f64; 2]> {
        let fold = usize::from(self.symmetry.max(1));
        if self.sector_points.is_empty() {
            return Vec::new();
        }
        #[allow(clippy::cast_precision_loss)]
        let step = TAU / (fold as f64);
        let mut out = Vec::with_capacity(self.sector_points.len() * fold);
        for k in 0..fold {
            #[allow(clippy::cast_precision_loss)]
            let rot = (k as f64) * step;
            let (sr, cr) = det::sin_cos(rot);
            for &[x, y] in &self.sector_points {
                out.push([x * cr - y * sr, x * sr + y * cr]);
            }
        }
        out
    }

    /// Maximum outer radius of the full drafted contour (m).
    pub fn outer_radius(&self) -> f64 {
        self.sector_points
            .iter()
            .map(|p| det::hypot(p[0], p[1]))
            .fold(self.pitch_radius, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polar(r: f64, deg: f64) -> [f64; 2] {
        let (s, c) = det::sin_cos(deg.to_radians());
        [r * c, r * s]
    }

    fn angle_of(p: [f64; 2]) -> f64 {
        det::atan2(p[1], p[0])
    }

    #[test]
    fn changing_symmetry_recanonicalises_sector_points() {
        let mut pat = CarvePattern::gear_guide(12);
        pat.sector_points.clear();
        for deg in [5.0, 12.0, 27.0] {
            pat.add_radial_point(polar(0.14, deg));
        }
        assert_eq!(pat.sector_points.len(), 3);
        // Stepping the fold 12x -> 36x must fold the drawn points into the new
        // 10-degree sector; replicating the old 30-degree doodle every 10
        // degrees overlapped teeth into nonsense.
        pat.set_symmetry(36);
        let step = TAU / 36.0;
        for p in &pat.sector_points {
            let a = angle_of(*p).rem_euclid(step);
            assert!(
                (a - angle_of(*p).rem_euclid(TAU)).abs() < 1e-9 || a < step * 1.000_001,
                "point {p:?} angle {} outside the new sector",
                angle_of(*p).to_degrees()
            );
            assert!(a < step, "canonical angle {a} >= step {step}");
        }
        assert_eq!(pat.sector_points.len(), 3, "no points lost or duplicated");
        let full = pat.full_contour();
        assert_eq!(full.len(), 3 * 36);
        for w in full.windows(2) {
            assert!(
                det::hypot(w[1][0] - w[0][0], w[1][1] - w[0][1]) > 1e-9,
                "duplicate consecutive contour points {:?} -> {:?}",
                w[0],
                w[1]
            );
        }
        // Angles are sorted ascending in the sector.
        let angles: Vec<f64> = pat
            .sector_points
            .iter()
            .map(|p| angle_of(*p).rem_euclid(step))
            .collect();
        assert!(angles.windows(2).all(|w| w[0] < w[1]), "{angles:?}");
    }

    #[test]
    fn a_point_across_the_sector_boundary_replaces_not_duplicates() {
        let mut pat = CarvePattern::gear_guide(12);
        pat.sector_points.clear();
        pat.add_radial_point(polar(0.14, 29.5));
        // 0.4 degrees is 0.9 degrees around the fold from 29.5 — the same place
        // on the folded sector, so it replaces rather than duplicates.
        pat.add_radial_point(polar(0.14, 0.4));
        assert_eq!(pat.sector_points.len(), 1, "{:?}", pat.sector_points);
        let a = angle_of(pat.sector_points[0]).to_degrees();
        assert!((a - 0.4).abs() < 1e-6, "kept the new point at {a} deg");
    }

    #[test]
    fn radial_symmetry_replicates_sector_points_around_circle() {
        let mut pat = CarvePattern::gear_guide(12);
        assert_eq!(pat.symmetry, 12);
        assert_eq!(pat.full_contour().len(), 48);
        // Drawing a point in ANY sector wraps cleanly into the canonical sector and mirrors 12x.
        pat.add_radial_point([-0.14, 0.02]);
        let full = pat.full_contour();
        assert_eq!(full.len(), pat.sector_points.len() * 12);
    }
}
