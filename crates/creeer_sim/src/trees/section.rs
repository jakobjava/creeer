//! What is left of a stem's section where it is cut (`docs/adr/0031-trees.md`, decision 4): the
//! disc less each notch (the half-plane past its depth), and whether it carries what stands on
//! it.
//!
//! The load is the weight above the cut, its line of action meeting the cut's plane at its centre
//! of mass (moved by the wind's moment, if any): an eccentric compression N at point P. Whether
//! what is left carries it is the plastic stress block along the grain
//! (`crate::solid::plastic`, `docs/adr/0047-felling-plasticity.md`): compression crushes at the
//! compressive strength while the far fibres hold in tension, the neutral axis settles where
//! the two plateaus balance N, and the section lets go when its resisting moment there is
//! spent. A notch past the middle shifts the centroid away from the load, the moment grows as
//! the section thins, and the tree goes over towards the notch — or away from it, if the lean
//! bears that way.

use creeer_math::det;
use creeer_math::glam::DVec2;

/// Corners of the disc's polygon.
const CORNERS: usize = 96;

/// A notch: the side it is cut from (rad about the stem, in the tree's frame), and how deep (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    pub azimuth: f64,
    pub depth: f64,
}

impl Notch {
    /// The unit direction it opens to.
    pub fn outward(&self) -> DVec2 {
        let (s, c) = det::sin_cos(self.azimuth);
        DVec2::new(c, s)
    }
}

/// What is left of the section.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// Its area (m²), centroid (m) and ∫(q − C)(q − C)ᵀ dA (m⁴: xx, yy, xy).
    pub area: f64,
    pub centre: DVec2,
    pub second: [f64; 3],
    /// Its outline, counter-clockwise.
    pub corners: Vec<DVec2>,
}

impl Section {
    /// A disc of `radius` (m) less `notches`; none if nothing is left.
    pub fn cut(radius: f64, notches: &[Notch]) -> Option<Self> {
        #[allow(clippy::cast_precision_loss)]
        let mut corners: Vec<DVec2> = (0..CORNERS)
            .map(|k| {
                let (s, c) = det::sin_cos(std::f64::consts::TAU * k as f64 / CORNERS as f64);
                DVec2::new(c, s) * radius
            })
            .collect();
        for n in notches {
            corners = clip(&corners, n.outward(), radius - n.depth);
            if corners.len() < 3 {
                return None;
            }
        }
        let (mut area, mut moment, mut xx, mut yy, mut xy) = (0.0, DVec2::ZERO, 0.0, 0.0, 0.0);
        for (k, a) in corners.iter().enumerate() {
            let b = corners[(k + 1) % corners.len()];
            let cross = a.x * b.y - b.x * a.y;
            area += 0.5 * cross;
            moment += (*a + b) * (cross / 6.0);
            xx += (a.x * a.x + a.x * b.x + b.x * b.x) * cross / 12.0;
            yy += (a.y * a.y + a.y * b.y + b.y * b.y) * cross / 12.0;
            xy += (a.x * b.y + 2.0 * a.x * a.y + 2.0 * b.x * b.y + b.x * a.y) * cross / 24.0;
        }
        if area <= 1e-6 * radius * radius {
            return None;
        }
        let centre = moment / area;
        Some(Self {
            area,
            centre,
            second: [
                xx - area * centre.x * centre.x,
                yy - area * centre.y * centre.y,
                xy - area * centre.x * centre.y,
            ],
            corners,
        })
    }

    /// J⁻¹·e: how the stress rises across the section per unit load at `at` (1/m³).
    fn slope(&self, at: DVec2) -> DVec2 {
        let [xx, yy, xy] = self.second;
        let det = xx * yy - xy * xy;
        let e = at - self.centre;
        DVec2::new(yy * e.x - xy * e.y, xx * e.y - xy * e.x) / det
    }

    /// Its use under compression `axial` (N) along the stem, its line through `at`, with the
    /// wood's bending (tensile) and compressive strengths along the grain (Pa): ≥ 1 the
    /// plastic stress block is spent and it goes over.
    pub fn utilisation(&self, axial: f64, at: DVec2, bending: f64, compression: f64) -> f64 {
        let [xx, yy, xy] = self.second;
        crate::solid::plastic::utilisation(
            &crate::solid::plastic::PlasticSection {
                polygons: std::slice::from_ref(&self.corners),
                centroid: self.centre,
                jxx: xx,
                jyy: yy,
                jxy: xy,
            },
            axial,
            at,
            bending,
            compression,
        )
    }

    /// Where it pivots when it goes under a load through `at`: the middle of its edge bearing
    /// most (its hinge: the corners within 2 % of the most stressed, of the stress's range), and
    /// the way it goes over (unit, in its plane: the way the stress rises).
    pub fn hinge(&self, at: DVec2) -> (DVec2, DVec2) {
        let g = self.slope(at);
        let stress: Vec<f64> = self.corners.iter().map(|q| g.dot(*q)).collect();
        let most = stress.iter().copied().fold(f64::MIN, f64::max);
        let least = stress.iter().copied().fold(f64::MAX, f64::min);
        let edge = most - 0.02 * (most - least);
        let (sum, n) = (self.corners.iter().zip(&stress))
            .filter(|(_, s)| **s >= edge)
            .fold((DVec2::ZERO, 0.0), |(sum, n), (q, _)| (sum + *q, n + 1.0));
        let point = if n > 0.0 { sum / n } else { self.centre };
        (point, g.normalize_or(DVec2::X))
    }
}

/// `polygon` clipped to the half-plane x·n ≤ d (Sutherland–Hodgman).
fn clip(polygon: &[DVec2], n: DVec2, d: f64) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (k, a) in polygon.iter().enumerate() {
        let b = polygon[(k + 1) % polygon.len()];
        let (fa, fb) = (a.dot(n) - d, b.dot(n) - d);
        if fa <= 0.0 {
            out.push(*a);
        }
        if (fa < 0.0) != (fb < 0.0) {
            out.push(*a + (b - *a) * (fa / (fa - fb)));
        }
    }
    out
}
