//! A felled tree's parts (`docs/adr/0031-trees.md`, decision 6): a span of its stem with the
//! branches still on it, as a rigid body: its mass, its centre and inertia (its crown's mass
//! where it hangs), and its stem's hull. Branches are cut off a node thinnest first, so a part
//! only counts how many are gone at each node. And a standing tree's trunk as the round
//! segments a character walks into.

use super::grow::{Node, Tree, combine};
use creeer_math::det;
use creeer_math::glam::{DMat3, DQuat, DVec2, DVec3};
use creeer_physics::world::shape::StaticShape;

/// Corners of a ring of the stem's hull.
const RING: usize = 12;
/// The stem's hull has a ring at least this often (m).
const RINGS_EVERY: f64 = 3.0;
/// The thinnest a hull's ring is drawn to (m): a stem's top is a point.
const TIP: f64 = 0.01;
/// A standing trunk's collision segments: round cylinders on the leaned spine (below), not
/// boxes: the drawn trunk is round (its mesh twelve-sided at best LOD, law 4), and a square
/// box of its area stands 11% of a radius proud at its faces and 25% at its corners — a pole
/// leaned on it slid on corners the player never saw, and rolled on the facets of a prism
/// trunk. Each segment is sized so its radius tapers by at most 4 mm along it (deviation
/// from the ideal tapered stem `radius(z)` at most 2 mm, at its mid radius) and its bow
/// chords sag at most ~1.4 mm (bow curvature ≤ 0.011 /m² over ≤1 m): within 4 mm everywhere
/// (stated tolerance, law 4), typically ~2 mm.
const SEGMENT_MAX: f64 = 1.0;
const SEGMENT_MIN: f64 = 0.2;
const TAPER_STEP: f64 = 0.004;
const THINNEST_SEGMENT: f64 = 0.03;

/// A part of a felled tree: the tree (to grow again), the span of its stem (m from its base), and
/// how many branches are cut off each node (thinnest first; none listed: none).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub species: u16,
    pub seed: u64,
    pub dbh: f64,
    pub from: f64,
    pub to: f64,
    pub cut: Vec<u8>,
}

impl Part {
    /// How many branches are off node `k`.
    pub fn off(&self, k: usize) -> usize {
        usize::from(self.cut.get(k).copied().unwrap_or(0))
    }
}

impl Tree {
    /// Node `node`'s branches, thinnest first: the order they are cut off in.
    pub fn cut_order(node: &Node) -> Vec<usize> {
        let mut order: Vec<usize> = (0..node.branches.len()).collect();
        order.sort_by(|a, b| {
            node.branches[*a]
                .radius
                .total_cmp(&node.branches[*b].radius)
        });
        order
    }

    /// The branches still on `part`: (node, branch) indices.
    pub fn kept(&self, part: &Part) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (k, node) in self.nodes.iter().enumerate() {
            if node.z < part.from || node.z >= part.to {
                continue;
            }
            for &b in Self::cut_order(node).iter().skip(part.off(k)) {
                out.push((k, b));
            }
        }
        out
    }

    /// `part`'s mass (kg), its centre (tree frame) and inertia about it.
    pub fn part_mass(&self, part: &Part) -> (f64, DVec3, DMat3) {
        let mut lumps = vec![self.stem(part.from, part.to)];
        for (k, b) in self.kept(part) {
            let node = &self.nodes[k];
            lumps.push(self.branch(node, &node.branches[b]));
        }
        combine(&lumps)
    }

    /// The corners of `part`'s stem hull (tree frame): rings along it.
    pub fn part_hull(&self, part: &Part) -> Vec<DVec3> {
        let to = part.to.min(self.height);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few
        let n = ((to - part.from) / RINGS_EVERY).ceil().max(1.0) as usize;
        let mut points = Vec::with_capacity((n + 1) * RING);
        for k in 0..=n {
            #[allow(clippy::cast_precision_loss)]
            let z = part.from + (to - part.from) * k as f64 / n as f64;
            // On the skeleton centreline at its mean surface radius: the hull a felled part
            // collides with before promotion is the stem the solid promotes from.
            let c = self.centreline_at(z);
            let r = self.surface_radius(z).max(TIP);
            for cc in 0..RING {
                #[allow(clippy::cast_precision_loss)]
                let (s, cs) = det::sin_cos(std::f64::consts::TAU * cc as f64 / RING as f64);
                points.push(c + DVec3::new(r * cs, r * s, 0.0));
            }
        }
        points
    }

    /// `part`'s hull with its base as the notch left it: rising from `pivot` (where it went
    /// over, in the cut's plane) towards `toward` (unit) at the notch's opening, so it turns on
    /// its hinge until the notch closes.
    pub fn notched_hull(&self, part: &Part, pivot: DVec2, toward: DVec2) -> Vec<DVec3> {
        let rise = det::tan(super::chop::OPENING);
        let mut points = self.part_hull(part);
        for p in points.iter_mut().filter(|p| p.z <= part.from) {
            p.z += (p.truncate() - pivot).dot(toward).max(0.0) * rise;
        }
        points
    }

    /// The round segments a standing trunk is to what walks into it, up to height `up_to`
    /// (m): cylinders on the skeleton centreline the render draws (`centreline_at`, in the
    /// tree frame `turn` puts at `base`: bow, crookedness and flare included, at the mean
    /// fluted `surface_radius`), each sized by the tolerance above. This rebases the
    /// failing-tests cylinders (which followed the old sinusoidal `bow_max` spine of the
    /// pre-skeleton tree) onto the one skeleton g3 now grows: same round shape and 4 mm
    /// tolerance, measured against `surface_radius(z)` on `centreline_at(z)` instead of
    /// the analytic `radius(z)` on a sine bow. A segment is shortened (down to
    /// `SEGMENT_MIN`) while the centreline chord's mid sagitta exceeds ~1.4 mm or the
    /// surface radius changes by more than `TAPER_STEP` along it, so the stated tolerance
    /// holds whatever the skeleton's local crookedness.
    pub fn trunk_collision(&self, base: DVec3, turn: DQuat, up_to: f64) -> Vec<StaticShape> {
        let mut out = Vec::new();
        let top = up_to.min(self.height);
        let on = |z: f64| base + turn * self.centreline_at(z);
        let mut z = 0.0;
        while z < top {
            let r_here = self.surface_radius(z);
            if r_here < THINNEST_SEGMENT {
                break;
            }
            let mut step = SEGMENT_MAX.min(top - z);
            loop {
                let next = z + step;
                let sagitta = (on(0.5 * (z + next)) - 0.5 * (on(z) + on(next))).length();
                let taper = (self.surface_radius(next) - r_here).abs();
                if step <= SEGMENT_MIN || (sagitta <= 0.0014 && taper <= TAPER_STEP) {
                    break;
                }
                step = (0.5 * step).max(SEGMENT_MIN).min(top - z);
            }
            let next = (z + step).min(top);
            let (a, b) = (on(z), on(next));
            let axis = b - a;
            let length = axis.length();
            if length <= 1e-12 {
                break;
            }
            out.push(StaticShape::Cylinder {
                center: 0.5 * (a + b),
                rotation: DQuat::from_rotation_arc(DVec3::Z, axis / length),
                radius: self.surface_radius(0.5 * (z + next)).max(TIP),
                length,
            });
            z = next;
        }
        out
    }
}
