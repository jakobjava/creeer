//! Wood seen along an edge that lies across all of it (`glide.rs`, ADR-0160): its surface, and how much
//! of it there is over a place.

use super::{Outline, STEP, reach};
use creeer_math::glam::DVec2;

/// Outlines this near one another touch (m).
const JOINT: f64 = 2.0e-5;

/// Wood seen along an edge that lies across all of it.
#[derive(Clone, Debug, Default)]
pub struct Profile(pub Vec<Outline>);

/// A place on a profile's surface: where, and the way the surface faces.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub at: DVec2,
    pub normal: DVec2,
}

impl Outline {
    /// From where to where along `way` from `p` it is.
    pub(super) fn along(&self, p: DVec2, way: DVec2) -> Option<(f64, f64)> {
        let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
        for (a, b) in self.0.iter().zip(self.0.iter().cycle().skip(1)) {
            // (Anticlockwise: its inside is on the left.)
            let out = -(*b - *a).perp().normalize_or_zero();
            let (off, goes) = ((p - *a).dot(out), way.dot(out));
            if goes.abs() < 1e-12 {
                if off > 0.0 {
                    return None;
                }
                continue;
            }
            let at = -off / goes;
            if goes > 0.0 {
                to = to.min(at);
            } else {
                from = from.max(at);
            }
        }
        (to > from).then_some((from, to))
    }
}

impl Profile {
    /// How much wood there is over `p` toward `way`, before the first air (m).
    pub fn over(&self, p: DVec2, way: DVec2) -> f64 {
        let mut parts: Vec<_> = self.0.iter().filter_map(|o| o.along(p, way)).collect();
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        parts.iter().fold(0.0, |end, (from, to)| {
            if *from <= end + JOINT {
                f64::max(end, *to)
            } else {
                end
            }
        })
    }

    /// Whether `p` is in it.
    pub fn has(&self, p: DVec2) -> bool {
        let within = |o: &Outline| {
            (o.0.iter().zip(o.0.iter().cycle().skip(1)))
                .all(|(a, b)| (*b - *a).perp_dot(p - *a) > -1e-12)
        };
        self.0.iter().any(within)
    }

    /// The surface nearest to `p`, no farther than `within` (m).
    pub fn nearest(&self, p: DVec2, within: f64) -> Option<Surface> {
        let mut best: Option<(f64, Surface)> = None;
        for o in &self.0 {
            for (a, b) in o.0.iter().zip(o.0.iter().cycle().skip(1)) {
                let long = *b - *a;
                let share = ((p - *a).dot(long) / long.length_squared().max(1e-18)).clamp(0.0, 1.0);
                // (A hair in from its ends: there it is another's as well.)
                let at = *a + long * share;
                let inside = *a + long * share.clamp(0.02, 0.98);
                let normal = -long.perp().normalize_or_zero();
                let far = (p - at).length();
                let covered = || self.has(inside + normal * JOINT);
                if far <= within && best.is_none_or(|b| far < b.0) && !covered() {
                    best = Some((far, Surface { at, normal }));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// How high the wood is that begins under `level` (m along `out`), where an edge that goes `way`
    /// is `s` on; none if there is none.
    pub(super) fn high(&self, (way, out): (DVec2, DVec2), s: f64, level: f64) -> Option<f64> {
        let side = way.perp().dot(out);
        let mut parts: Vec<(f64, f64)> = (self.0.iter())
            .filter_map(|o| reach(&o.0, way, (s - 0.5 * STEP, s + 0.5 * STEP)))
            .map(|(lo, hi)| if side > 0.0 { (lo, hi) } else { (-hi, -lo) })
            .collect();
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        parts.iter().fold(None, |top, &(from, to)| match top {
            Some(t) if from <= t + JOINT => Some(f64::max(t, to)),
            _ if from < level => Some(to),
            _ => top,
        })
    }
}
