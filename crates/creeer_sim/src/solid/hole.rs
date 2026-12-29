//! A hole felt from inside: what is as wide as it stands in its middle (ADR-0157).

use super::SolidBody;
use creeer_math::glam::DVec3;

/// What stands in a hole feels its walls so deep under its mouth (m).
const FEELS: f64 = 1.0e-3;
/// So nearly round, and as wide as what is set in it, it is one (of its radius).
const ROUND: f64 = 0.06;
/// Its middle is found by halves of what is on both sides, so many times over: a many-sided hole's
/// opposite walls stand square to it alone.
const TIMES: usize = 6;

impl SolidBody {
    /// The middle of the round hole `radius` wide that goes `into` the face `at` is on, if `at` is over
    /// one (in this body's frame).
    pub fn hole_at(&self, at: DVec3, into: DVec3, radius: f64) -> Option<DVec3> {
        let x = into.any_orthonormal_vector();
        let y = into.cross(x);
        let far = |p: DVec3, way: DVec3| Some(self.raycast(p, way, 2.0 * radius)?.distance);
        let mut p = at + into * FEELS;
        // (In the wood itself it is over none.)
        if self.raycast(at - into * FEELS, into, 3.0 * FEELS).is_some() {
            return None;
        }
        for _ in 0..TIMES {
            for way in [x, y] {
                p += way * (0.5 * (far(p, way)? - far(p, -way)?));
            }
        }
        let round = [x, y, (x + y).normalize(), (x - y).normalize()]
            .into_iter()
            .flat_map(|w| [w, -w])
            .all(|w| far(p, w).is_some_and(|d| (d / radius - 1.0).abs() < ROUND));
        round.then(|| p - into * FEELS)
    }
}
