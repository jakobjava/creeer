//! Rays marched over the ground's density field: where a line first crosses the
//! surface, and the normal there.

use super::Hit;
use creeer_math::glam::DVec3;

/// How close to the ground's surface a ray's march stops (m).
const SURFACE: f64 = 1e-5;
/// The longest step a march over the ground takes (m): the density is a distance only
/// to first order.
const MARCH: f64 = 1.0;

/// Where the ray from `origin` along `direction` (normalised here) first meets `ground` within
/// `length` (m).
pub fn ground_ray(
    ground: &dyn super::super::ground::Ground,
    origin: DVec3,
    direction: DVec3,
    length: f64,
) -> Option<Hit> {
    let d = direction.normalize();
    march(ground, origin, d, length).map(|(t, normal)| Hit {
        distance: t,
        point: origin + d * t,
        normal,
        body: None,
    })
}

/// `g` as a unit vector, or `fallback` when `g` is the zero vector (at a ground centre).
fn unit_or(g: DVec3, fallback: DVec3) -> DVec3 {
    if g.length_squared() > 0.0 {
        g.normalize()
    } else {
        fallback
    }
}

/// A ray marched over the ground's density (a distance to first order) within `length`:
/// where it crosses the surface, and the normal there.
pub(super) fn march(
    ground: &dyn super::super::ground::Ground,
    o: DVec3,
    d: DVec3,
    length: f64,
) -> Option<(f64, DVec3)> {
    let density = |t: f64| ground.density_gradient(o + d * t);
    // Newton along the ray (the density falls by g·d a metre), kept within the bracket of
    // the last point outside and the first inside, bisecting where it would leave it: two
    // or three evaluations where the density is near a distance (marched in steps and
    // bisected, a character's legs took 25 a tick on the terrain).
    let (mut lo, mut hi) = (0.0, f64::INFINITY);
    let mut t = 0.0;
    for _ in 0..64 {
        let (v, g) = density(t);
        if v <= 0.0 {
            hi = t;
            if t == 0.0 {
                return Some((0.0, unit_or(g, -d)));
            }
        } else {
            lo = t;
        }
        if hi - lo <= SURFACE || v.abs() <= SURFACE * g.length() {
            return (v <= SURFACE * g.length()).then(|| (t, unit_or(g, -d)));
        }
        let slope = g.dot(d);
        let newton = (slope < 0.0).then(|| t - v / slope);
        t = match newton {
            Some(n) if n > lo && n < hi.min(length + SURFACE) => n,
            // Leaving the bracket: halve it; before any point inside, step on by the
            // distance (at most `MARCH`) up to the ray's end.
            _ if hi.is_finite() => 0.5 * (lo + hi),
            _ => (lo + (0.9 * v / g.length().max(1e-9)).clamp(SURFACE, MARCH)).min(length),
        };
        if !hi.is_finite() && lo >= length {
            return None;
        }
    }
    hi.is_finite().then(|| (hi, unit_or(density(hi).1, -d)))
}
