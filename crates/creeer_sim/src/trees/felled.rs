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
            let r = self.radius(z).max(TIP);
            for c in 0..RING {
                #[allow(clippy::cast_precision_loss)]
                let (s, cs) = det::sin_cos(std::f64::consts::TAU * c as f64 / RING as f64);
                points.push(DVec3::new(r * cs, r * s, z));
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
    /// (m): cylinders on the leaned, bowed spine the render draws (`spine::world_spine`:
    /// in the leaned frame (+z up the leaned stem, `leaned`) the centreline sits at
    /// `bow·sin(πz/H)` aside of the axis at height `z`, the frame contract in
    /// `tests_hinge.rs`), each sized by the tolerance above. The tree's base at `base`, its
    /// leaned frame `leaned`, its centreline bow `bow` (m at mid-height, stem-local:
    /// `spine::bow_max`).
    pub fn trunk_collision(
        &self,
        base: DVec3,
        leaned: DQuat,
        bow: DVec2,
        up_to: f64,
    ) -> Vec<StaticShape> {
        let mut out = Vec::new();
        let top = up_to.min(self.height);
        let spine_at = |z: f64| {
            let s = det::sin(std::f64::consts::PI * z / self.height.max(1e-9));
            base + leaned * DVec3::new(bow.x * s, bow.y * s, z)
        };
        let mut z = 0.0;
        while z < top {
            let r_mid = self.radius(z);
            if r_mid < THINNEST_SEGMENT {
                break;
            }
            // |dr/dz| = r·taper/(H−z): the length over which the radius tapers by TAPER_STEP.
            let slope = r_mid * self.taper / (self.height - z).max(0.05);
            let step = (TAPER_STEP / slope.max(1e-12)).clamp(SEGMENT_MIN, SEGMENT_MAX);
            let next = (z + step).min(top);
            let (a, b) = (spine_at(z), spine_at(next));
            let axis = b - a;
            let length = axis.length();
            if length <= 1e-12 {
                break;
            }
            out.push(StaticShape::Cylinder {
                center: 0.5 * (a + b),
                rotation: DQuat::from_rotation_arc(DVec3::Z, axis / length),
                radius: self.radius(0.5 * (z + next)).max(TIP),
                length,
            });
            z = next;
        }
        out
    }
}
