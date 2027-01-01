//! Which of many bodies touch: asked once for all of them, not pair by pair.

use super::World;
use super::narrow::pose;
use super::shape::{Pose, Shape};
use super::shape_cull::{overlaps, shape_bounds_and_ball};
use creeer_math::glam::DVec3;

type Bounds = (DVec3, DVec3);

/// A body's shapes where they are, each with its box, and the box about them all.
struct Laid<'a> {
    shapes: Vec<(Pose, &'a Shape, Bounds)>,
    all: Bounds,
}

impl World {
    /// The pairs among `bodies` (as places in it, the lower first, in order) of which either
    /// [touches](World::touches_body) the other. A crown of 300 shapes among its fifty fallen
    /// branches, asked pair by pair, took 130 to 230 ms.
    pub fn touching_among(&self, bodies: &[usize], margin: f64) -> Vec<(usize, usize)> {
        let laid: Vec<Laid> = bodies.iter().map(|&b| self.laid(b)).collect();
        let mut out = Vec::new();
        for (i, a) in laid.iter().enumerate() {
            for (j, b) in laid.iter().enumerate().skip(i + 1) {
                if bodies[i] != bodies[j]
                    && overlaps(a.all, b.all, margin)
                    && (self.meets(a, (b, bodies[j]), margin)
                        || self.meets(b, (a, bodies[i]), margin))
                {
                    out.push((i, j));
                }
            }
        }
        out
    }

    fn laid(&self, body: usize) -> Laid<'_> {
        let body = &self.bodies[body];
        let s = &body.structure;
        let none = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let shapes: Vec<_> = (body.shapes.iter())
            .map(|(node, shape)| {
                let at = pose(s.position[*node], s.orientation[*node]);
                (at, shape, shape_bounds_and_ball(shape, &at, false).0)
            })
            .collect();
        let all = (shapes.iter()).fold(none, |all, (_, _, b)| (all.0.min(b.0), all.1.max(b.1)));
        Laid { shapes, all }
    }

    /// Whether a shape of `a` touches body `index`, laid out as `b`.
    fn meets(&self, a: &Laid, (b, index): (&Laid, usize), margin: f64) -> bool {
        (a.shapes.iter())
            .filter(|(_, _, bounds)| overlaps(*bounds, b.all, margin))
            .filter(|(_, _, bounds)| b.shapes.iter().any(|s| overlaps(*bounds, s.2, margin)))
            .any(|(at, shape, _)| {
                !(self.touching_probes(&[(*at, *shape)], margin, None, Some(index))).is_empty()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Body;
    use super::*;
    use creeer_math::glam::DQuat;

    /// Bodies strewn about, leaning and laid on each other: the same pairs as asked one by one.
    #[test]
    fn the_pairs_are_those_asked_one_by_one() {
        let mut world = World::new(1.0 / 60.0);
        let mut roll = 7_u64;
        let mut next = || {
            roll = (roll.wrapping_mul(6_364_136_223_846_793_005)).wrapping_add(1_442_695_040);
            f64::from(u32::try_from(roll >> 33).expect("31 bits")) / f64::from(1_u32 << 31)
        };
        for k in 0..40 {
            let at = DVec3::new(next(), next(), next()) * 2.5;
            let half = DVec3::new(0.02 + 0.1 * next(), 0.02 + 0.1 * next(), 0.2 + 0.6 * next());
            let shape = if k % 5 == 0 {
                Shape::Sphere { radius: half.z }
            } else {
                Shape::Box { half }
            };
            let mut body = Body::rigid(shape, 1.0, at, 1.0 / 60.0);
            let turn = DQuat::from_xyzw(next() - 0.5, next() - 0.5, next() - 0.5, next() - 0.5);
            body.structure.orientation[0] = turn.normalize();
            world.add(body);
        }
        let all: Vec<usize> = (0..40).collect();
        let margin = 5.0e-3;
        let mut one_by_one = Vec::new();
        for i in 0..40 {
            for j in i + 1..40 {
                if world.touches_body(i, j, margin) || world.touches_body(j, i, margin) {
                    one_by_one.push((i, j));
                }
            }
        }
        assert!(one_by_one.len() > 20, "{} pairs", one_by_one.len());
        assert_eq!(world.touching_among(&all, margin), one_by_one);
    }
}
