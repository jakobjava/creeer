//! Orbital analysis: which body something orbits, sphere-of-influence and Hill radii, Roche
//! limits, Lagrange points, and the classic transfer formulas.
//!
//! None of this steers the physics (everything pulls on everything, ADR-0007); it is what
//! the map view, the generator and the player's calculations use.

use creeer_math::det;
use creeer_math::glam::DVec3;

/// Laplace's sphere-of-influence radius of a body of `mu` orbiting `mu_primary` at
/// distance `a` (m): a·(μ/μₚ)^{2/5}.
pub fn sphere_of_influence(a: f64, mu: f64, mu_primary: f64) -> f64 {
    a * det::pow(mu / mu_primary, 0.4)
}

/// Hill radius (m): a·(1 − e)·∛(μ/3μₚ). Moons are long-term stable within about half of it
/// (prograde) — the generator's limit.
pub fn hill_radius(a: f64, e: f64, mu: f64, mu_primary: f64) -> f64 {
    a * (1.0 - e) * det::cbrt(mu / (3.0 * mu_primary))
}

/// Rigid-body Roche limit (m): inside it a moon held together by its own gravity alone is
/// torn apart by its primary's tides: d = R·∛(2ρₚ/ρₘ) (fluid bodies: 2.44·R·∛(ρₚ/ρₘ)).
pub fn roche_limit(primary_radius: f64, primary_density: f64, moon_density: f64) -> f64 {
    primary_radius * det::cbrt(2.0 * primary_density / moon_density)
}

/// Speed needed to escape from distance `r` (m/s).
pub fn escape_speed(mu: f64, r: f64) -> f64 {
    (2.0 * mu / r).sqrt()
}

/// Speed of a circular orbit of radius `r` (m/s).
pub fn circular_speed(mu: f64, r: f64) -> f64 {
    (mu / r).sqrt()
}

/// Speed at distance `r` on an orbit of semi-major axis `a` (vis-viva, m/s).
/// "No such orbit" is 0 m/s (audit m2, signature unchanged): a negative v² (the
/// claimed radius and axis cannot belong to one conic), a non-positive radius or
/// gravitational parameter, or any non-finite input. Taking √negative used to
/// return a silent NaN. A negative `a` is a hyperbola and is fine.
pub fn vis_viva(mu: f64, r: f64, a: f64) -> f64 {
    if !mu.is_finite() || !r.is_finite() || !a.is_finite() || mu < 0.0 || r <= 0.0 {
        return 0.0;
    }
    let v2 = mu * (2.0 / r - 1.0 / a);
    if !v2.is_finite() || v2 < 0.0 {
        0.0
    } else {
        v2.sqrt()
    }
}

/// The two burns of a Hohmann transfer between circular orbits of radii `r1` and `r2`
/// (m/s), and the transfer time (s).
pub fn hohmann(mu: f64, r1: f64, r2: f64) -> (f64, f64, f64) {
    let a = 0.5 * (r1 + r2);
    let dv1 = (vis_viva(mu, r1, a) - circular_speed(mu, r1)).abs();
    let dv2 = (circular_speed(mu, r2) - vis_viva(mu, r2, a)).abs();
    (dv1, dv2, std::f64::consts::PI * (a * a * a / mu).sqrt())
}

/// For every body, the body it orbits (`None` for the most massive), chosen as the
/// heaviest-first hierarchy of spheres of influence: a body belongs to the smallest sphere
/// of influence of a heavier body that contains it.
pub fn primaries(mu: &[f64], x: &[DVec3]) -> Vec<Option<usize>> {
    let n = mu.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| mu[b].total_cmp(&mu[a]).then(a.cmp(&b)));
    let mut parent = vec![None; n];
    let mut soi = vec![f64::INFINITY; n];
    for (rank, &i) in order.iter().enumerate() {
        if rank == 0 {
            continue;
        }
        let mut best: Option<usize> = None;
        for &j in &order[..rank] {
            let inside = (x[i] - x[j]).length() < soi[j];
            if inside && best.is_none_or(|b| soi[j] < soi[b]) {
                best = Some(j);
            }
        }
        parent[i] = best;
        if let Some(p) = best {
            soi[i] = sphere_of_influence((x[i] - x[p]).length(), mu[i], mu[p]);
        }
    }
    parent
}

/// The body an object at `x` orbits, given the bodies' hierarchy from [`primaries`]: the
/// smallest sphere of influence that contains it.
pub fn primary_of(mu: &[f64], x: &[DVec3], parents: &[Option<usize>], p: DVec3) -> usize {
    let mut best: Option<(usize, f64)> = None;
    for i in 0..mu.len() {
        // The top of the hierarchy reaches everywhere.
        let soi = parents[i].map_or(f64::INFINITY, |q| {
            sphere_of_influence((x[i] - x[q]).length(), mu[i], mu[q])
        });
        if (p - x[i]).length() < soi && best.is_none_or(|(_, s)| soi < s) {
            best = Some((i, soi));
        }
    }
    best.map_or(0, |(i, _)| i)
}

/// The five Lagrange points of a pair (primary at `x1` with `mu1`, secondary at `x2` with
/// `mu2`), in inertial coordinates, for the pair's instantaneous configuration: the
/// equilibria of the frame turning with the line between them, about their barycentre.
/// `v1`, `v2` give the orbital plane (L4 leads the secondary, L5 trails it).
///
/// Degenerate configuration (audit m2): coincident bodies have no separation
/// direction or scale, so every point collapses to their common position. When the
/// relative velocity is parallel to the separation (zero relative angular
/// momentum) there is no orbital plane and no turning frame: L1–L3 keep the
/// positions the mass ratio and separation alone define on the line between the
/// bodies, and L4/L5 keep their equilateral geometry in one deterministic
/// arbitrary plane ([`any_perpendicular`]), so their lead/trail meaning is void
/// but the points stay finite instead of NaN.
pub fn lagrange_points(
    (x1, v1, mu1): (DVec3, DVec3, f64),
    (x2, v2, mu2): (DVec3, DVec3, f64),
) -> [DVec3; 5] {
    let d = x2 - x1;
    let r = d.length();
    if !d.is_finite() || r <= 0.0 || !r.is_finite() {
        return [x1, x1, x1, x1, x1];
    }
    let ex = d / r;
    let h = d.cross(v2 - v1);
    let hn = h.length();
    // `normalize()` (not h / hn) on the ordinary path: it is the arithmetic the
    // generated systems were seeded with, and the golden-hash test pins it.
    let ez = if hn > 0.0 && hn.is_finite() {
        h.normalize()
    } else {
        any_perpendicular(ex)
    };
    let ey = ez.cross(ex); // direction of the secondary's motion
    let m = mu2 / (mu1 + mu2);
    let bary = x1 + d * m;
    // Collinear points: positions along ex (in units of r, from the barycentre) where
    // gravity of both and the centrifugal term balance:
    // f(u) = u − (1−m)(u+m)/|u+m|³ − m(u−1+m)/|u−1+m|³ = 0.
    let balance = |u: f64| {
        let (a, b) = (u + m, u - 1.0 + m);
        u - (1.0 - m) * a / (a.abs() * a * a) - m * b / (b.abs() * b * b)
    };
    let hill = det::cbrt(m / 3.0);
    let solve = |mut u: f64| {
        for _ in 0..100 {
            let f = balance(u);
            let h = 1e-7 * u.abs().max(1e-3);
            let slope = (balance(u + h) - balance(u - h)) / (2.0 * h);
            let step = f / slope;
            u -= step;
            if step.abs() < 1e-15 {
                break;
            }
        }
        u
    };
    let l1 = solve(1.0 - m - hill);
    let l2 = solve(1.0 - m + hill);
    let l3 = solve(-1.0 - m);
    let (s60, c60) = (0.75f64.sqrt(), 0.5);
    // L4/L5 form equilateral triangles with both bodies.
    let l4 = x1 + (ex * c60 + ey * s60) * r;
    let l5 = x1 + (ex * c60 - ey * s60) * r;
    [
        bary + ex * (l1 * r),
        bary + ex * (l2 * r),
        bary + ex * (l3 * r),
        l4,
        l5,
    ]
}

/// A deterministic unit vector perpendicular to `unit` (assumed unit and finite):
/// the world axis least aligned with it, projected out and normalised. Ties resolve
/// in x, y, z order, so the choice is stable frame to frame. Used only where the
/// geometry leaves a direction undefined (no orbital plane, audit m2): a view then
/// gets a fixed finite frame instead of NaN. The least-aligned axis is at most
/// 1/√3 along `unit`, so the projection is never shorter than √(2/3).
fn any_perpendicular(unit: DVec3) -> DVec3 {
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    let mut best = axes[0];
    let mut best_dot = unit.dot(best).abs();
    for &axis in &axes[1..] {
        let dot = unit.dot(axis).abs();
        if dot < best_dot {
            best = axis;
            best_dot = dot;
        }
    }
    let p = best - unit * unit.dot(best);
    p / p.length()
}

/// Axes of the frame turning with a pair: x towards the secondary, y along their orbital
/// angular momentum (the world is Y-up: a prograde orbit turns about +Y), z = x × y, which
/// points against the secondary's motion.
///
/// Degenerate configuration (audit m2): coincident bodies have no separation
/// direction, so the axes are the identity axes (the frame is the inertial frame
/// at the primary). With a separation but no relative angular momentum the x axis
/// is kept and y is one deterministic perpendicular to it ([`any_perpendicular`]),
/// so the frame stays orthonormal and `to_corotating`/`from_corotating` remain
/// exact inverses.
fn corotating_axes(x1: DVec3, v1: DVec3, x2: DVec3, v2: DVec3) -> (DVec3, DVec3, DVec3) {
    let d = x2 - x1;
    let r = d.length();
    if !d.is_finite() || r <= 0.0 || !r.is_finite() {
        return (DVec3::X, DVec3::Y, DVec3::Z);
    }
    let ex = d.normalize();
    let h = d.cross(v2 - v1);
    let hn = h.length();
    let ey = if hn > 0.0 && hn.is_finite() {
        h.normalize()
    } else {
        any_perpendicular(ex)
    };
    (ex, ey, ex.cross(ey))
}

/// Maps a point at time t into the frame turning with a pair at that time: origin at the
/// primary, axes from [`corotating_axes`] (for drawing trajectories in the co-rotating view,
/// where L-points stand still; L4, ahead of the secondary, has z < 0).
pub fn to_corotating(p: DVec3, (x1, v1): (DVec3, DVec3), (x2, v2): (DVec3, DVec3)) -> DVec3 {
    let (ex, ey, ez) = corotating_axes(x1, v1, x2, v2);
    let q = p - x1;
    DVec3::new(q.dot(ex), q.dot(ey), q.dot(ez))
}

/// Maps a co-rotating point back to inertial coordinates (the inverse of
/// [`to_corotating`] for the same pair state).
pub fn from_corotating(c: DVec3, (x1, v1): (DVec3, DVec3), (x2, v2): (DVec3, DVec3)) -> DVec3 {
    let (ex, ey, ez) = corotating_axes(x1, v1, x2, v2);
    x1 + ex * c.x + ey * c.y + ez * c.z
}

#[cfg(test)]
#[path = "analysis_tests.rs"]
mod tests;
