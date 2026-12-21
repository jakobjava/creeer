//! Closest points between two segments (`sat.rs`'s crossed-edge contacts).

use creeer_math::glam::DVec3;

/// Closest points between segments p1–q1 and p2–q2.
pub(super) fn closest_points(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> (DVec3, DVec3) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (c, b) = (d1.dot(r), d1.dot(d2));
    // A zero-length segment is a point: closest point on the other segment to it.
    if a == 0.0 && e == 0.0 {
        return (p1, p2);
    }
    if a == 0.0 {
        return (p1, p2 + d2 * (f / e).clamp(0.0, 1.0));
    }
    if e == 0.0 {
        return (p1 + d1 * (-c / a).clamp(0.0, 1.0), p2);
    }
    // Parallel when sin²θ = denom/(a·e) is negligible (sinθ < 1e-6, as `hull_sat`
    // skips parallel edges): a relative test, so millimetre edges still meet.
    let denom = a * e - b * b;
    let mut s = if denom > 1e-12 * a * e {
        ((b * f - c * e) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (b * s + f) / e;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (p1 + d1 * s, p2 + d2 * t)
}
