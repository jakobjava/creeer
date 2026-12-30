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
        for (k, o) in self.0.iter().enumerate() {
            for (a, b) in o.0.iter().zip(o.0.iter().cycle().skip(1)) {
                let long = (*b - *a).length();
                let way = (*b - *a) / long.max(1e-12);
                let share = (p - *a).dot(way);
                let far = |on: f64| (*a + way * on - p).length();
                let nearer = |far: f64| far <= within && best.is_none_or(|b| far < b.0);
                if long < 1e-9 || !nearer(far(share.clamp(0.0, long))) {
                    continue;
                }
                let normal = -way.perp();
                let open = self.open(k, (*a, way, long), normal);
                let on = (open.into_iter())
                    .map(|(from, to)| share.clamp(from, to))
                    .min_by(|a, b| far(*a).total_cmp(&far(*b)));
                if let Some(on) = on.filter(|on| nearer(far(*on))) {
                    let at = *a + way * on;
                    best = Some((far(on), Surface { at, normal }));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// From where to where along the edge of outline `k` that goes `long` along `way` from `a`, facing
    /// `normal`, no other lies on it. (Asked at but one place of it, an edge covered there was passed
    /// over, and the surface found was up to 4 mm farther; measured 2026-12-30.)
    fn open(
        &self,
        k: usize,
        (a, way, long): (DVec2, DVec2, f64),
        normal: DVec2,
    ) -> Vec<(f64, f64)> {
        let mut covers: Vec<_> = (self.0.iter().enumerate())
            .filter(|(other, _)| *other != k)
            .filter_map(|(_, o)| o.along(a + normal * JOINT, way))
            .filter(|(from, to)| *to > 0.0 && *from < long)
            .collect();
        covers.sort_by(|a, b| a.0.total_cmp(&b.0));
        // (Shorter than that it is but where two meet.)
        let least = (2.0 * JOINT).min(0.5 * long);
        let (mut open, mut end) = (Vec::new(), 0.0_f64);
        for (from, to) in covers.into_iter().chain([(long, long)]) {
            if from - end > least {
                open.push((end, from));
            }
            end = end.max(to);
        }
        open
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
