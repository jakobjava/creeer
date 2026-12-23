//! The surface of what is held, as hands and fingers meet it (ADR-0128): the convex shape its
//! corners span, by its faces' planes. (A solid or a structure: the box about it.)

use super::Load;
use creeer_math::glam::DVec3;
use creeer_physics::world::hull::Hull;

/// The directions a ball's surface is stood in for by.
const BALL: u32 = 64;
/// The most sweeps finding the nearest point takes.
const SWEEPS: usize = 12;

/// A convex shape in its load's frame.
#[derive(Clone, Debug)]
pub struct Shape {
    /// Its faces: outward normals and how far out each is (m).
    pub planes: Vec<(DVec3, f64)>,
    corners: Vec<DVec3>,
}

impl Shape {
    /// `load`'s shape.
    pub fn of(load: &Load) -> Self {
        if let Some(r) = load.ball {
            // Evenly about the ball (a golden spiral).
            let turn = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
            let out: Vec<DVec3> = (0..BALL)
                .map(|k| {
                    let y = 1.0 - 2.0 * (f64::from(k) + 0.5) / f64::from(BALL);
                    let (s, c) = creeer_math::det::sin_cos(turn * f64::from(k));
                    let flat = (1.0 - y * y).sqrt();
                    DVec3::new(c * flat, y, s * flat)
                })
                .collect();
            return Self {
                planes: (out.iter()).map(|n| (*n, n.dot(load.centre) + r)).collect(),
                corners: out.iter().map(|n| load.centre + *n * r).collect(),
            };
        }
        if let Ok((hull, at)) = Hull::new(&load.points) {
            let hull = hull.about(-at);
            return Self {
                planes: hull.faces().iter().map(|f| (f.normal, f.offset)).collect(),
                corners: load.points.to_vec(),
            };
        }
        let (c, h) = (load.centre, load.half);
        Self {
            planes: (DVec3::AXES.into_iter())
                .flat_map(|a| [(a, a.dot(c + h)), (-a, -a.dot(c - h))])
                .collect(),
            corners: (0..8)
                .map(|k| {
                    let s = |b: usize| if k & b == 0 { -1.0 } else { 1.0 };
                    c + h * DVec3::new(s(1), s(2), s(4))
                })
                .collect(),
        }
    }

    /// How far it reaches along `way` (m from its frame's origin).
    pub fn support(&self, way: DVec3) -> f64 {
        (self.corners.iter())
            .map(|p| p.dot(way))
            .fold(f64::MIN, f64::max)
    }

    /// The point of it nearest `p` (about: by sweeps over the faces `p` is beyond), kept beyond
    /// the plane `and` too, if given.
    pub fn nearest(&self, p: DVec3, and: Option<(DVec3, f64)>) -> DVec3 {
        let mut q = p;
        for _ in 0..SWEEPS {
            let mut moved = false;
            for (n, d) in self.planes.iter().chain(and.iter()) {
                let out = n.dot(q) - d;
                if out > 1e-6 {
                    q -= *n * out;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        q
    }

    /// How far `p` is from it (m; negative inside, its depth).
    pub fn apart(&self, p: DVec3) -> f64 {
        let out = (self.planes.iter())
            .map(|(n, d)| n.dot(p) - d)
            .fold(f64::MIN, f64::max);
        if out <= 0.0 {
            return out;
        }
        (p - self.nearest(p, None)).length().max(out)
    }
}
