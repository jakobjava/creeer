//! 2D radial-symmetry part pattern on white paper (`N`): gear/cam/wheel draft guide (ADR-0045).
use crate::draft::Guide;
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
pub struct RadialPattern {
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
impl RadialPattern {
    /// One-tooth sector for a `teeth`-tooth wooden spur gear, from named module
    /// geometry (straight flanks — research §1.2): `m=2R/N`, +1.00·m / −1.25·m, `π·m/2` at pitch.
    pub fn gear_guide(teeth: u16) -> Self {
        let n = teeth.clamp(6, 36);
        let pitch_radius = f64::from(n) * 0.01;
        let bore_radius = (pitch_radius * 0.26).clamp(0.028, 0.070);
        let module = 2.0 * pitch_radius / f64::from(n);
        let r_tip = pitch_radius + module;
        let r_root = (pitch_radius - 1.25 * module).max(pitch_radius * 0.52);
        let step = TAU / f64::from(n);
        // Half-thickness at pitch is step/4; tip half-angle 0.16·step fitted,
        // root half-angle interpolated so pitch thickness π·m/2 is exact.
        let centre = 0.5 * step;
        let t = (pitch_radius - r_root) / (r_tip - r_root);
        let half_tip = 0.16 * step;
        let half_root = (0.25 * step - t * half_tip) / (1.0 - t);
        let pts = [
            (r_root, centre - half_root),
            (r_tip, centre - half_tip),
            (r_tip, centre + half_tip),
            (r_root, centre + half_root),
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
    /// Inserts a paper point into the canonical sector, sorted by angle.
    pub fn add_radial_point(&mut self, pt: [f64; 2]) {
        let r = det::hypot(pt[0], pt[1]);
        if r < self.bore_radius * 1.12 || r > 0.55 {
            return;
        }
        let fold = self.symmetry.max(1);
        let step = TAU / f64::from(fold);
        let a = sector_angle(pt, step);
        let (s, c) = det::sin_cos(a);
        let canon = [r * c, r * s];
        let eps = step * 0.04;
        // Wrap-aware dedup (drafting #15): across the boundary replaces.
        if let Some(existing) = self
            .sector_points
            .iter_mut()
            .find(|p| angle_gap(sector_angle(**p, step), a, step) < eps)
        {
            *existing = canon;
        } else {
            self.sector_points.push(canon);
        }
        self.sector_points
            .sort_by(|p, q| sector_angle(*p, step).total_cmp(&sector_angle(*q, step)));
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
    /// Changes the fold, re-canonicalising sector points into the new sector
    /// (drafting #15); points folding onto one angle merge, keeping larger r.
    pub fn set_symmetry(&mut self, n: u16) {
        self.symmetry = n.clamp(1, 36);
        let step = TAU / f64::from(self.symmetry);
        let mut pts: Vec<[f64; 2]> = self
            .sector_points
            .iter()
            .map(|&p| {
                let r = det::hypot(p[0], p[1]);
                let (s, c) = det::sin_cos(sector_angle(p, step));
                [r * c, r * s]
            })
            .collect();
        pts.sort_by(|p, q| {
            sector_angle(*p, step)
                .total_cmp(&sector_angle(*q, step))
                .then_with(|| det::hypot(p[0], p[1]).total_cmp(&det::hypot(q[0], q[1])))
        });
        let eps = step * 0.04;
        let mut out: Vec<[f64; 2]> = Vec::with_capacity(pts.len());
        for p in pts {
            let a = sector_angle(p, step);
            match out
                .iter_mut()
                .find(|q| angle_gap(sector_angle(**q, step), a, step) < eps)
            {
                Some(existing) => {
                    if det::hypot(p[0], p[1]) > det::hypot(existing[0], existing[1]) {
                        *existing = p;
                    }
                }
                None => out.push(p),
            }
        }
        self.sector_points = out;
    }
    /// Whether a sector point lies within `tol` metres of `pt` canonicalised.
    pub fn hits_point(&self, pt: [f64; 2], tol: f64) -> bool {
        self.nearest_sector_point(pt).is_some_and(|(_, d)| d <= tol)
    }
    /// Erases the sector point nearest `pt` within `tol` metres (the
    /// proximity eraser replacing pop-last-point). Returns whether removed.
    pub fn remove_at(&mut self, pt: [f64; 2], tol: f64) -> bool {
        let Some((idx, d)) = self.nearest_sector_point(pt) else {
            return false;
        };
        if d > tol {
            return false;
        }
        self.sector_points.remove(idx);
        true
    }
    /// Nearest sector point to the canonical form of `pt`: index and metres.
    fn nearest_sector_point(&self, pt: [f64; 2]) -> Option<(usize, f64)> {
        let r = det::hypot(pt[0], pt[1]);
        if r <= 1e-12 {
            return None;
        }
        let step = TAU / f64::from(self.symmetry.max(1));
        let (s, c) = det::sin_cos(sector_angle(pt, step));
        let canon = [r * c, r * s];
        self.sector_points
            .iter()
            .enumerate()
            .map(|(i, p)| (i, det::hypot(p[0] - canon[0], p[1] - canon[1])))
            .min_by(|a, b| a.1.total_cmp(&b.1))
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
    /// Tip (outer) layout radius (m): the drafted contour's largest radius.
    pub fn tip_radius(&self) -> f64 {
        self.outer_radius()
    }
    /// Root layout radius (m): smallest drafted radius (pitch if none drawn).
    pub fn root_radius(&self) -> f64 {
        self.sector_points
            .iter()
            .map(|p| det::hypot(p[0], p[1]))
            .fold(self.pitch_radius, f64::min)
    }
    /// Pencil construction geometry (never ink/buildable — the [`Guide`]
    /// contract): bore/pitch/root/tip circles, spokes, 4 mm step tick crosses.
    pub fn layout_guides(&self) -> Vec<Guide> {
        let centre = [0.0, 0.0];
        let mut radii = vec![self.bore_radius, self.pitch_radius];
        if !self.sector_points.is_empty() {
            radii.push(self.root_radius());
            radii.push(self.tip_radius());
        }
        let mut out: Vec<Guide> = radii
            .into_iter()
            .map(|radius| Guide::Circle { centre, radius })
            .collect();
        let fold = usize::from(self.symmetry.max(1));
        if fold > 1 {
            let spoke_r = self.tip_radius() * 1.18;
            let tick = 0.004;
            for k in 0..fold {
                #[allow(clippy::cast_precision_loss)]
                let a = TAU * (k as f64) / (fold as f64);
                let (s, c) = det::sin_cos(a);
                out.push(Guide::Line {
                    a: centre,
                    b: [spoke_r * c, spoke_r * s],
                });
                let p = [self.pitch_radius * c, self.pitch_radius * s];
                for (ux, uy) in [(c, s), (s, -c)] {
                    out.push(Guide::Line {
                        a: [p[0] - tick * ux, p[1] - tick * uy],
                        b: [p[0] + tick * ux, p[1] + tick * uy],
                    });
                }
            }
        }
        out
    }
    /// RON boundary validation (drafting #3, patterns): finite sane metre radii.
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=36).contains(&self.symmetry) {
            return Err(format!("pattern symmetry {} outside 1..=36", self.symmetry));
        }
        for (label, value) in [
            ("pitch_radius", self.pitch_radius),
            ("bore_radius", self.bore_radius),
            ("thickness", self.thickness),
        ] {
            if !value.is_finite() || value <= 0.0 || value > 1.0 {
                return Err(format!("pattern {label} {value} is not a sane metre value"));
            }
        }
        if self.pitch_radius <= self.bore_radius {
            return Err("pattern pitch radius is not outside its bore".into());
        }
        // Expanded contour ≤512 vertices keeps the O(n²) per-frame check cheap.
        if self.sector_points.len() * usize::from(self.symmetry) > 512 {
            return Err("pattern expanded contour exceeds 512 vertices".into());
        }
        for p in &self.sector_points {
            let r = det::hypot(p[0], p[1]);
            if !p[0].is_finite() || !p[1].is_finite() || r < self.bore_radius || r > 1.0 {
                return Err(format!("pattern sector point {p:?} is not sane"));
            }
        }
        Ok(())
    }
    /// Whether the full contour is simple (no crossings/touches/duplicates).
    pub fn contour_is_simple(&self) -> bool {
        let pts = self.full_contour();
        let n = pts.len();
        if n < 3 {
            return true;
        }
        let seg = |i: usize| (pts[i], pts[(i + 1) % n]);
        for i in 0..n {
            let (a, b) = seg(i);
            if det::hypot(b[0] - a[0], b[1] - a[1]) <= 1e-12 {
                return false;
            }
            for j in i + 1..n {
                if j == i + 1 || (i == 0 && j == n - 1) {
                    continue;
                }
                let (c, d) = seg(j);
                if segments_touch(a, b, c, d) {
                    return false;
                }
            }
        }
        true
    }
}
/// Polar angle of `pt` canonicalised into `[0, step)` (radians).
fn sector_angle(pt: [f64; 2], step: f64) -> f64 {
    det::atan2(pt[1], pt[0]).rem_euclid(step)
}
/// Smallest angular distance on a circle of period `step` (radians), wrap-aware.
fn angle_gap(a: f64, b: f64, step: f64) -> f64 {
    let d = (a - b).abs();
    d.min(step - d)
}
/// Signed area ×2 of triangle `a-b-c` (m²): the orientation test sign.
fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
/// Whether segments `a-b` and `c-d` meet at all: proper crossing, or any
/// touching — endpoint on segment (vertex-on-edge, duplicate vertices) and
/// collinear overlap included. Orientation tolerance 1e-12 m².
fn segments_touch(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    const EPS: f64 = 1e-12;
    let s = |x: f64| {
        if x > EPS {
            1
        } else if x < -EPS {
            -1
        } else {
            0
        }
    };
    let (o1, o2, o3, o4) = (
        s(orient(a, b, c)),
        s(orient(a, b, d)),
        s(orient(c, d, a)),
        s(orient(c, d, b)),
    );
    (o1 * o2 < 0 && o3 * o4 < 0)
        || (o1 == 0 && on_segment(a, c, b))
        || (o2 == 0 && on_segment(a, d, b))
        || (o3 == 0 && on_segment(c, a, d))
        || (o4 == 0 && on_segment(c, b, d))
}
/// Whether `p` (collinear with `a-b` by the caller's orientation test) lies
/// within segment `a-b`, with a 1e-12 m tolerance on the bounding box.
fn on_segment(a: [f64; 2], p: [f64; 2], b: [f64; 2]) -> bool {
    p[0] >= a[0].min(b[0]) - 1e-12
        && p[0] <= a[0].max(b[0]) + 1e-12
        && p[1] >= a[1].min(b[1]) - 1e-12
        && p[1] <= a[1].max(b[1]) + 1e-12
}
