//! Rays through the world (G1.2): what a straight line from a point first meets, and where:
//! the ground, fixed geometry, or a body's shape. For a character's legs finding the ground
//! under them, a tool finding what it strikes, a player's eye finding what it looks at.

use super::World;
use super::shape::StaticShape;
use crate::structure::NodeId;
use creeer_math::glam::{DQuat, DVec3};

mod cylinder;
mod ground;
mod shape;
use cylinder::hit_cylinder;
pub use ground::ground_ray;
use ground::march;

/// What a ray met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// How far along the ray (m).
    pub distance: f64,
    /// Where (world).
    pub point: DVec3,
    /// The surface's outward normal there.
    pub normal: DVec3,
    /// The body and node it belongs to, or none for the ground and fixed geometry.
    pub body: Option<(usize, NodeId)>,
}

/// Where a ray (origin, unit direction) enters the slab |n·x − c| ≤ h, as (entry, exit)
/// along it, or `None` if it misses.
fn slab(o: f64, d: f64, half: f64) -> Option<(f64, f64)> {
    if d.abs() < 1e-15 {
        return (o.abs() <= half).then_some((f64::NEG_INFINITY, f64::INFINITY));
    }
    let (a, b) = ((-half - o) / d, (half - o) / d);
    Some((a.min(b), a.max(b)))
}

/// A ray against a box of `half` extents at `centre`, turned by `turn`: distance and normal.
/// With `skip_inside` an origin strictly inside does not answer (see `World::support_ray`).
fn hit_box(
    o: DVec3,
    d: DVec3,
    centre: DVec3,
    turn: DQuat,
    half: DVec3,
    skip_inside: bool,
) -> Option<(f64, DVec3)> {
    let inv = turn.conjugate();
    let (lo, ld) = (inv * (o - centre), inv * d);
    let (mut near, mut far, mut axis) = (f64::NEG_INFINITY, f64::INFINITY, 0);
    for k in 0..3 {
        let (a, b) = slab(lo[k], ld[k], half[k])?;
        if a > near {
            (near, axis) = (a, k);
        }
        far = far.min(b);
    }
    if near > far || far < 0.0 {
        return None;
    }
    if near < 0.0 {
        if skip_inside {
            return None;
        }
        // The origin is inside: it meets the box at once, through its nearest face
        // (the axis of least penetration), as every shape answers alike.
        let mut nearest = (f64::INFINITY, 0, 1.0);
        for k in 0..3 {
            let pen = half[k] - lo[k].abs();
            if pen < nearest.0 {
                nearest = (pen, k, if lo[k] < 0.0 { -1.0 } else { 1.0 });
            }
        }
        let mut n = DVec3::ZERO;
        n[nearest.1] = nearest.2;
        return Some((0.0, turn * n));
    }
    let mut n = DVec3::ZERO;
    n[axis] = -ld[axis].signum();
    Some((near, turn * n))
}

/// A ray against a convex hull (its faces' planes, in its frame at `centre`, `turn`).
fn hit_hull(
    o: DVec3,
    d: DVec3,
    centre: DVec3,
    turn: DQuat,
    hull: &super::hull::Hull,
    skip_inside: bool,
) -> Option<(f64, DVec3)> {
    let inv = turn.conjugate();
    let (lo, ld) = (inv * (o - centre), inv * d);
    hull.surfaces()
        .filter_map(|s| hit_surface(lo + s.origin(), ld, s, skip_inside))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(t, n)| (t, turn * n))
}

fn hit_surface(
    lo: DVec3,
    ld: DVec3,
    surface: super::hull::Surface<'_>,
    skip_inside: bool,
) -> Option<(f64, DVec3)> {
    let (mut near, mut far, mut normal) = (f64::NEG_INFINITY, f64::INFINITY, DVec3::ZERO);
    for i in 0..surface.len() {
        let (n, d) = surface.plane(i);
        let (dn, on) = (n.dot(ld), n.dot(lo) - d);
        if dn.abs() < 1e-15 {
            if on > 0.0 {
                return None;
            }
            continue;
        }
        let t = -on / dn;
        if dn < 0.0 {
            if t > near {
                (near, normal) = (t, n);
            }
        } else {
            far = far.min(t);
        }
    }
    if near <= far && near >= 0.0 {
        Some((near, normal))
    } else if near < 0.0 && far >= 0.0 && near <= far && !skip_inside {
        // Inside (`far` is the exit ahead, so the origin is within the hull, not
        // merely before it): the face whose plane the origin is closest behind.
        let face = (0..surface.len())
            .map(|i| surface.plane(i))
            .max_by(|a, b| (a.0.dot(lo) - a.1).total_cmp(&(b.0.dot(lo) - b.1)))
            .expect("a hull has faces");
        Some((0.0, face.0))
    } else {
        None
    }
}

/// A ray against a ball.
fn hit_ball(
    o: DVec3,
    d: DVec3,
    centre: DVec3,
    radius: f64,
    skip_inside: bool,
) -> Option<(f64, DVec3)> {
    let m = o - centre;
    let (b, c) = (m.dot(d), m.length_squared() - radius * radius);
    if skip_inside && c < 0.0 {
        return None;
    }
    let disc = b * b - c;
    if c > 0.0 && b > 0.0 || disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()).max(0.0);
    // Inside (t clamped to 0) the radial direction at the origin; at the very centre
    // there is none, so against the ray: never the zero vector.
    let n = (m + d * t).normalize_or_zero();
    Some((t, if n == DVec3::ZERO { -d } else { n }))
}

/// A ray against a capsule of `radius` (m) round the segment `(a, b)`: where the ray from
/// `origin` along unit `dir` first meets it, as distance (m) and surface normal, or `None`.
/// The one capsule ray: structure members are drawn and aimed at as capsules round their
/// nodes, and feet find the ground on them, so both ask here.
pub fn capsule_ray(
    origin: DVec3,
    dir: DVec3,
    (a, b): (DVec3, DVec3),
    radius: f64,
) -> Option<(f64, DVec3)> {
    let axis = b - a;
    let l2 = axis.length_squared();
    let da = dir.dot(axis);
    let w = origin - a;
    let denom = l2 - da * da;
    let s = if denom.abs() < 1e-12 * l2.max(1e-30) {
        (w.dot(axis) / l2.max(1e-30)).clamp(0.0, 1.0)
    } else {
        ((w.dot(axis) - da * dir.dot(w)) / denom).clamp(0.0, 1.0)
    };
    let on_axis = a + axis * s;
    let t_closest = (on_axis - origin).dot(dir);
    let gap2 = (origin + dir * t_closest - on_axis).length_squared();
    let r2 = radius * radius;
    if gap2 > r2 || t_closest < 0.0 {
        return None;
    }
    let t = (t_closest - (r2 - gap2).sqrt()).max(0.0);
    let hit = origin + dir * t;
    let sh = ((hit - a).dot(axis) / l2.max(1e-30)).clamp(0.0, 1.0);
    // On the axis itself (inside, at the centre) there is no radial direction: against
    // the ray, never zero, as for a ball.
    let radial = hit - (a + axis * sh);
    let normal = if radial.length_squared() > 0.0 {
        radial.normalize()
    } else {
        -dir
    };
    Some((t, normal))
}

impl World {
    /// Where the ray from `origin` along `direction` (normalised here) first meets the ground
    /// within `length` (m), the bodies and fixed geometry left out: what stands between a
    /// character's eye and what it reaches for, whatever has moved since.
    pub fn ground_ray(&self, origin: DVec3, direction: DVec3, length: f64) -> Option<Hit> {
        ground_ray(self.ground.as_ref()?.as_ref(), origin, direction, length)
    }

    /// What the ray from `origin` along `direction` (normalised here) meets first within
    /// `length` (m), body `skip`'s shapes left out (a character's own).
    pub fn ray(
        &self,
        origin: DVec3,
        direction: DVec3,
        length: f64,
        skip: Option<usize>,
    ) -> Option<Hit> {
        self.ray_inner(origin, direction, length, skip, false)
    }

    /// As [`World::ray`], for finding support below a point that may lie inside matter:
    /// a character standing in a pile, or laid out with its own segments about its hips.
    /// A shape strictly containing the origin does not answer — its nearest face is
    /// beside or above the point, never the surface supporting the feet below it, and
    /// answering at distance 0 there put the support at the hips. The terrain still
    /// answers from inside, as it always has.
    pub fn support_ray(
        &self,
        origin: DVec3,
        direction: DVec3,
        length: f64,
        skip: Option<usize>,
    ) -> Option<Hit> {
        self.ray_inner(origin, direction, length, skip, true)
    }

    fn ray_inner(
        &self,
        origin: DVec3,
        direction: DVec3,
        length: f64,
        skip: Option<usize>,
        skip_inside: bool,
    ) -> Option<Hit> {
        let d = direction.normalize();
        let mut best: Option<Hit> = None;
        let offer =
            |best: &mut Option<Hit>, t: f64, normal: DVec3, body: Option<(usize, NodeId)>| {
                if t <= length && best.is_none_or(|b| t < b.distance) {
                    *best = Some(Hit {
                        distance: t,
                        point: origin + d * t,
                        normal,
                        body,
                    });
                }
            };
        for s in &self.statics {
            match s {
                StaticShape::Plane { normal, offset } => {
                    let side = normal.dot(origin) - offset;
                    let dn = normal.dot(d);
                    if skip_inside && side < 0.0 {
                        // Strictly inside the solid: passed through (see `support_ray`).
                    } else if side <= 0.0 {
                        // Inside the solid (or on it): met at once, any way it points.
                        offer(&mut best, 0.0, *normal, None);
                    } else if dn < 0.0 {
                        let t = (offset - normal.dot(origin)) / dn;
                        if t >= 0.0 {
                            offer(&mut best, t, *normal, None);
                        }
                    }
                }
                StaticShape::Box {
                    center,
                    rotation,
                    half,
                } => {
                    if let Some((t, n)) = hit_box(origin, d, *center, *rotation, *half, skip_inside)
                    {
                        offer(&mut best, t, n, None);
                    }
                }
                StaticShape::Cylinder {
                    center,
                    rotation,
                    radius,
                    length,
                } => {
                    if let Some((t, n)) =
                        hit_cylinder(origin, d, *center, *rotation, *radius, *length, skip_inside)
                    {
                        offer(&mut best, t, n, None);
                    }
                }
            }
        }
        for (b, body) in self.bodies.iter().enumerate() {
            if Some(b) == skip {
                continue;
            }
            let s = &body.structure;
            for (node, shape) in &body.shapes {
                let (c, q) = (s.position[*node], s.orientation[*node]);
                // Too far from the line to reach it, or behind or beyond it.
                let along = (c - origin).dot(d);
                let reach = shape.bounding_radius();
                if along < -reach
                    || along > length + reach
                    || ((c - origin) - d * along).length() > reach
                {
                    continue;
                }
                if let Some((t, n)) = shape.ray_mode(c, q, origin, d, skip_inside) {
                    offer(&mut best, t, n, Some((b, *node)));
                }
            }
        }
        if let Some(ground) = &self.ground {
            let within = best.map_or(length, |b| b.distance);
            if let Some((t, n)) = march(ground.as_ref(), origin, d, within) {
                offer(&mut best, t, n, None);
            }
        }
        best
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests2;
