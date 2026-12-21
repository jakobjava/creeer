//! A shape's own ray, reach and distance queries (split from `ray.rs` for the
//! file-length gate): where a ray enters it, how far it reaches, how far outside it.

use super::super::shape::Shape;
use super::{hit_ball, hit_box, hit_hull};
use creeer_math::glam::{DQuat, DVec3};

impl Shape {
    /// Where the ray from `origin` along unit `direction` enters this shape at `centre`,
    /// turned by `turn`: how far along it, and the surface's outward normal there.
    pub fn ray(
        &self,
        centre: DVec3,
        turn: DQuat,
        origin: DVec3,
        direction: DVec3,
    ) -> Option<(f64, DVec3)> {
        self.ray_mode(centre, turn, origin, direction, false)
    }

    /// As [`Shape::ray`], but with `skip_inside` a shape the origin lies strictly
    /// inside does not answer (see `World::support_ray`).
    pub(crate) fn ray_mode(
        &self,
        centre: DVec3,
        turn: DQuat,
        origin: DVec3,
        direction: DVec3,
        skip_inside: bool,
    ) -> Option<(f64, DVec3)> {
        match self {
            Self::Sphere { radius } => hit_ball(origin, direction, centre, *radius, skip_inside),
            Self::Box { half } => hit_box(origin, direction, centre, turn, *half, skip_inside),
            Self::Hull(hull) => hit_hull(origin, direction, centre, turn, hull, skip_inside),
        }
    }

    /// How far this shape, turned by `turn`, reaches from its centre along unit `direction`
    /// (m; its support).
    pub fn extent(&self, turn: DQuat, direction: DVec3) -> f64 {
        let d = turn.conjugate() * direction;
        match self {
            Self::Sphere { radius } => *radius,
            Self::Box { half } => (d * *half).abs().element_sum(),
            Self::Hull(hull) => hull.vertices()[hull.support(d)].dot(d),
        }
    }

    /// How far `point` lies outside this shape at `centre`, turned by `turn` (m; negative
    /// inside): exact for a ball and a box; for a hull the farthest face plane inside
    /// (exact depth there), and outside the true distance to the nearest face polygon —
    /// a point on one face near a joint is on the hull even where a neighbour's infinite
    /// plane extension reports it outside (a bowed trunk's aim point, centimetres deep).
    pub fn distance(&self, centre: DVec3, turn: DQuat, point: DVec3) -> f64 {
        let local = turn.conjugate() * (point - centre);
        match self {
            Self::Sphere { radius } => local.length() - radius,
            Self::Box { half } => {
                let q = local.abs() - *half;
                q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
            }
            Self::Hull(hull) => {
                if hull.detail.is_some() {
                    return crate::world::scratch::with(|s| {
                        super::super::hull_narrow::nearest_surface(local, hull, &mut s.ring).0
                    });
                }
                let plane_max = (hull.faces().iter())
                    .map(|f| f.normal.dot(local) - f.offset)
                    .fold(f64::NEG_INFINITY, f64::max);
                if plane_max <= 0.0 {
                    return plane_max;
                }
                // Outside: nearest face polygon (its ring is convex and planar).
                let verts = hull.vertices();
                hull.faces()
                    .iter()
                    .map(|f| face_polygon_distance(local, verts, &f.ring, f.normal))
                    .fold(f64::INFINITY, f64::min)
            }
        }
    }
}

/// Distance from `p` to a convex planar face polygon (`ring` CCW from outside, unit
/// `normal`): the plane distance when `p` projects inside the polygon, else the nearest
/// edge distance.
fn face_polygon_distance(p: DVec3, verts: &[DVec3], ring: &[usize], normal: DVec3) -> f64 {
    if ring.len() < 3 {
        return f64::INFINITY;
    }
    let at = |i: usize| verts[ring[i]];
    let plane = (p - at(0)).dot(normal).abs();
    let proj = p - normal * (p - at(0)).dot(normal);
    let inside = (0..ring.len()).all(|i| {
        let (a, b) = (at(i), at((i + 1) % ring.len()));
        (b - a).cross(proj - a).dot(normal) >= -1e-12
    });
    if inside {
        return plane;
    }
    (0..ring.len())
        .map(|i| {
            let (a, b) = (at(i), at((i + 1) % ring.len()));
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-30)).clamp(0.0, 1.0);
            (p - (a + ab * t)).length()
        })
        .fold(f64::INFINITY, f64::min)
}
