//! A ray against a capped cylinder (split from `ray.rs` for the file-length gate):
//! a standing trunk's round segments, aimed at as the player aims at the drawn trunk.

use creeer_math::glam::{DQuat, DVec3};

/// A ray against a capped cylinder of `radius` (m) and `length` (m) along its turn's Z at
/// `centre`: side quadratic in the turn's frame, caps as planes, the nearer entry within
/// the length; direction `d` is unit.
pub(super) fn hit_cylinder(
    o: DVec3,
    d: DVec3,
    centre: DVec3,
    turn: DQuat,
    radius: f64,
    length: f64,
    skip_inside: bool,
) -> Option<(f64, DVec3)> {
    let inv = turn.conjugate();
    let (lo, ld) = (inv * (o - centre), inv * d);
    let half = 0.5 * length;
    // Origin inside: met at once through the nearest surface — the side at
    // `radius − ρ` or a cap at `half − |z|`, whichever is nearer — as every
    // shape answers alike; on the axis there is no radial direction, so
    // against the ray, never zero.
    let rho = lo.truncate().length();
    if skip_inside && rho < radius && lo.z.abs() < half {
        return None;
    }
    if rho <= radius && lo.z.abs() <= half {
        let n = if radius - rho <= half - lo.z.abs() {
            if rho > 0.0 {
                let r = lo.truncate() / rho;
                DVec3::new(r.x, r.y, 0.0)
            } else {
                -ld
            }
        } else {
            DVec3::new(0.0, 0.0, if lo.z < 0.0 { -1.0 } else { 1.0 })
        };
        return Some((0.0, turn * n.normalize_or_zero()));
    }
    let mut best: Option<(f64, DVec3)> = None;
    let offer = |best: &mut Option<(f64, DVec3)>, t: f64, n: DVec3| {
        if t >= 0.0 && best.as_ref().is_none_or(|(bt, _)| t < *bt) {
            *best = Some((t, turn * n));
        }
    };
    // Side: (lo + t ld) in the XY disc.
    let (a2, b2) = (
        ld.truncate().length_squared(),
        2.0 * ld.truncate().dot(lo.truncate()),
    );
    let disc = b2 * b2 - 4.0 * a2 * (lo.truncate().length_squared() - radius * radius);
    if a2 > 1e-24 && disc >= 0.0 {
        let t = (-b2 - disc.sqrt()) / (2.0 * a2);
        let z = lo.z + ld.z * t;
        if t >= 0.0 && z.abs() <= half {
            let radial = (lo.truncate() + ld.truncate() * t).normalize_or_zero();
            offer(&mut best, t, DVec3::new(radial.x, radial.y, 0.0));
        }
    }
    // Caps.
    if ld.z.abs() > 1e-24 {
        for side in [-1.0, 1.0] {
            let t = (side * half - lo.z) / ld.z;
            if t >= 0.0 {
                let p = lo + ld * t;
                if p.truncate().length() <= radius {
                    offer(&mut best, t, DVec3::new(0.0, 0.0, side));
                }
            }
        }
    }
    best
}
