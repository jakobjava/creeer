//! Finding contacts: sort and sweep over bounding balls, then exact shape pairs.

use super::anchor::SAME_BUMP;
use super::ground::contacts_kept;
use super::shape::{Pose, RawContact, Shape, StaticShape};
use super::{World, narrow};
use crate::structure::NodeId;
use creeer_math::glam::DVec3;
use rayon::prelude::*;

/// A contact found at the start of a step: body A, node A, body and node B (or fixed
/// geometry), and its geometry.
pub(super) type Found = (usize, NodeId, Option<(usize, NodeId)>, RawContact);

const SKIN: f64 = 0.005;

/// A collision shape at its current place.
pub(in crate::world) struct Item {
    pub body: usize,
    pub node: NodeId,
    pub shape: Shape,
    pub pose: Pose,
    /// Bounding radius plus the speculative margin.
    reach: f64,
    margin: f64,
    /// A ball about the shape's middle in its node's frame (`ball`), for bodies on several nodes.
    middle: (DVec3, f64),
    /// The shape's world AABB (lo, hi; m): the midphase cull — a shape is only
    /// narrowphase-tested where its box actually overlaps the other's (a
    /// compound body's far-flung hulls have node-centred balls metres wide
    /// but thin boxes of their own).
    bounds: (DVec3, DVec3),
}

/// A shape's world AABB at `pose`.
fn shape_bounds(shape: &Shape, pose: &Pose) -> (DVec3, DVec3) {
    match shape {
        Shape::Sphere { radius } => {
            let r = DVec3::splat(*radius);
            (pose.position - r, pose.position + r)
        }
        Shape::Box { half } => {
            let m = creeer_math::glam::DMat3::from_quat(pose.rotation).abs();
            let e = m * *half;
            (pose.position - e, pose.position + e)
        }
        Shape::Hull(hull) => hull.vertices().iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), v| {
                let p = pose.position + pose.rotation * *v;
                (lo.min(p), hi.max(p))
            },
        ),
    }
}

/// A fixed shape's world AABB (plane: none, it is never culled), for the
/// statics midphase cull in `detect`.
fn static_bounds(fixed: &StaticShape) -> Option<(DVec3, DVec3)> {
    match fixed {
        StaticShape::Plane { .. } => None,
        StaticShape::Box {
            center,
            rotation,
            half,
        } => {
            let e = creeer_math::glam::DMat3::from_quat(*rotation).abs() * *half;
            Some((*center - e, *center + e))
        }
        StaticShape::Cylinder {
            center,
            rotation,
            radius,
            length,
        } => {
            // Axis extents: half length along the axis plus the disc's reach
            // perpendicular to it, per world axis.
            let axis = *rotation * DVec3::Z;
            let e = axis.abs() * (0.5 * length)
                + DVec3::new(
                    (1.0 - axis.x * axis.x).max(0.0).sqrt(),
                    (1.0 - axis.y * axis.y).max(0.0).sqrt(),
                    (1.0 - axis.z * axis.z).max(0.0).sqrt(),
                ) * radius;
            Some((*center - e, *center + e))
        }
    }
}

/// Whether two AABBs overlap when grown by `margin` (m).
fn overlaps(a: (DVec3, DVec3), b: (DVec3, DVec3), margin: f64) -> bool {
    (a.0.x - margin <= b.1.x && b.0.x - margin <= a.1.x)
        && (a.0.y - margin <= b.1.y && b.0.y - margin <= a.1.y)
        && (a.0.z - margin <= b.1.z && b.0.z - margin <= a.1.z)
}

/// How far apart (m) two shapes of one body lie in its rest shape at least, to meet each other
/// (`World::meet_within`): a member's prisms on fastened nodes lie a few millimetres apart.
const REST_APART: f64 = 0.01;

/// A ball about a shape's middle, in its node's frame: centre and radius.
fn ball(shape: &Shape) -> (DVec3, f64) {
    match shape {
        Shape::Hull(h) => {
            let (lo, hi) = (h.vertices().iter()).fold(
                (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                |(lo, hi), &v| (lo.min(v), hi.max(v)),
            );
            let centre = 0.5 * (lo + hi);
            let radius = (h.vertices().iter())
                .map(|&v| (v - centre).length())
                .fold(0.0, f64::max);
            (centre, radius)
        }
        _ => (DVec3::ZERO, shape.bounding_radius()),
    }
}

impl World {
    /// Only a free rigid pair can use constant centre velocities and
    /// spins for the relative sweep. A joint, a controlled hand or a
    /// deforming member can drive a node independently during this solve.
    fn free_motion(&self) -> Vec<bool> {
        let mut free: Vec<_> = self
            .bodies
            .iter()
            .map(|b| {
                !b.held
                    && b.structure.node_count() == 1
                    && b.structure.element_count() == 0
                    && !b.structure.is_anchored()
            })
            .collect();
        let joints = self.joints.iter().map(|j| (j.a, j.b));
        let struts = self.struts.iter().map(|s| (s.a, s.b));
        for (a, b) in joints.chain(struts) {
            free[a.0] = false;
            if let Some((i, _)) = b {
                free[i] = false;
            }
        }
        for grip in &self.grips {
            free[grip.a.0] = false;
        }
        free
    }

    /// Whether two shapes of one body meet each other (G2.5, ADR-0034): a structure's members
    /// on nodes apart in its rest shape. A built structure is one body, and its members folding
    /// through themselves as it collapses are stopped by the same contact laws as any other.
    /// Shapes that may touch in the rest shape never do: the halves of one member's prisms
    /// meeting at its nodes, members fastened together, the next node along a member. Each
    /// shape's ball about its own middle, measured in the rest shape (nodes' orientations are
    /// turns from it), apart by more than `REST_APART`. (About its node instead, a 1 m member's
    /// half-prism reached 0.5 m, and a frame's arms 40° apart passed through each other.)
    fn meet_within(&self, a: &Item, b: &Item) -> bool {
        if a.node == b.node {
            return false;
        }
        let rest = &self.bodies[a.body].structure.rest;
        let ((ca, ra), (cb, rb)) = (a.middle, b.middle);
        ((rest[a.node] + ca) - (rest[b.node] + cb)).length() > ra + rb + REST_APART
    }

    fn items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        for (b, body) in self.bodies.iter().enumerate() {
            // (A step restricted to some bodies meets no others: its groups were found
            // closed against them at the step's start, `turn.rs`.)
            if !self.in_step(b) {
                continue;
            }
            let s = &body.structure;
            // Shapes of a body on several nodes may meet each other (`meet_within`).
            let many = s.node_count() > 1;
            for (node, shape) in &body.shapes {
                let node = *node;
                let radius = shape.bounding_radius();
                // Exact rigid-body speed bound for shapes offset from their node
                // on a large single-node compound body (>8 hulls, e.g. a crown):
                // linear + ω × r_centre + |ω|·r_local avoids inflated margins.
                let speed = if !many && body.shapes.len() > 8 {
                    let (local_c, local_r) = ball(shape);
                    let world_c = s.orientation[node] * local_c;
                    (s.velocity[node] + s.angular_velocity[node].cross(world_c)).length()
                        + s.angular_velocity[node].length() * local_r
                } else {
                    s.velocity[node].length() + s.angular_velocity[node].length() * radius
                };
                // Far enough to meet anything this body could reach in this step, twice over.
                let margin = SKIN + 2.0 * speed * self.dt;
                let pose = Pose {
                    position: s.position[node],
                    rotation: s.orientation[node],
                };
                items.push(Item {
                    body: b,
                    node,
                    shape: shape.clone(),
                    bounds: shape_bounds(shape, &pose),
                    pose,
                    reach: radius + margin,
                    margin,
                    middle: if many {
                        ball(shape)
                    } else {
                        (DVec3::ZERO, radius)
                    },
                });
            }
        }
        items
    }

    /// Contacts at the start of the step, as (body A, node A, body and node B or fixed,
    /// geometry).
    pub(super) fn detect(&self) -> Vec<Found> {
        let mut items = self.items();
        // Sort and sweep along x: only shapes whose x ranges overlap are compared.
        items.sort_by(|a, b| {
            (a.pose.position.x - a.reach)
                .total_cmp(&(b.pose.position.x - b.reach))
                .then(a.body.cmp(&b.body))
                .then(a.node.cmp(&b.node))
        });
        let mut found = Vec::new();
        // Sleeping bodies need no contacts among themselves or with fixed geometry.
        let asleep = |body: usize| self.bodies[body].sleep.asleep;
        // Bodies joined do not collide with each other, unless their joint says so; nor do
        // bodies let pass.
        let unjoined = self.unjoined_pairs();
        let free = self.free_motion();
        // Fixed shapes' AABBs once for the whole step (the statics midphase cull).
        let static_boxes: Vec<Option<(DVec3, DVec3)>> =
            self.statics.iter().map(static_bounds).collect();
        let bumps = super::anchor::bumps(&self.anchors);
        let surfs = super::hull_sat::surf_caches(&items);
        let joined = |a: usize, b: usize| unjoined.binary_search(&(a.min(b), a.max(b))).is_ok();
        let one = |(i, a): (usize, &Item)| {
            let mut local = Vec::new();
            for (kb, b) in items[i + 1..].iter().enumerate() {
                let j = i + 1 + kb;
                if b.pose.position.x - b.reach > a.pose.position.x + a.reach {
                    break;
                }
                if (asleep(a.body) && asleep(b.body))
                    || (a.pose.position - b.pose.position).length() > a.reach + b.reach
                    || (!unjoined.is_empty() && joined(a.body, b.body))
                    || (a.body == b.body && !self.meet_within(a, b))
                {
                    continue;
                }
                let margin = a.margin + b.margin;
                if !overlaps(a.bounds, b.bounds, margin) {
                    continue;
                }
                // Pay for the tighter sweep where multiple shapes can
                // multiply the same speculative contact across a body.
                // An isolated shape pair already takes just one SAT query.
                let contacts = if free[a.body]
                    && free[b.body]
                    && (self.bodies[a.body].shapes.len() > 1
                        || self.bodies[b.body].shapes.len() > 1)
                    && let (Shape::Hull(ha), Shape::Hull(hb)) = (&a.shape, &b.shape)
                {
                    let motion = |i: &Item| {
                        let s = &self.bodies[i.body].structure;
                        (s.velocity[i.node], s.angular_velocity[i.node])
                    };
                    let ((va, wa), (vb, wb)) = (motion(a), motion(b));
                    let sweep = super::hull_sat::Sweep {
                        dt: self.dt,
                        relative_velocity: vb - va,
                        spin: [wa, wb],
                        skin: 2.0 * SKIN,
                    };
                    let (ca, cb) = (&surfs[i], &surfs[j]);
                    match (ca, cb) {
                        (Some(ca), Some(cb)) => super::hull_sat::with_sweep_cached(
                            ca,
                            cb,
                            ha.bounding_radius(),
                            hb.bounding_radius(),
                            margin,
                            Some(&sweep),
                        ),
                        _ => super::hull_sat::with_sweep(
                            (a.pose, ha),
                            (b.pose, hb),
                            margin,
                            Some(&sweep),
                        ),
                    }
                } else {
                    match (&a.shape, &b.shape) {
                        (Shape::Hull(ha), Shape::Hull(hb)) => match (&surfs[i], &surfs[j]) {
                            (Some(ca), Some(cb)) => super::hull_sat::with_sweep_cached(
                                ca,
                                cb,
                                ha.bounding_radius(),
                                hb.bounding_radius(),
                                margin,
                                None,
                            ),
                            _ => narrow::shapes((a.pose, &a.shape), (b.pose, &b.shape), margin),
                        },
                        _ => narrow::shapes((a.pose, &a.shape), (b.pose, &b.shape), margin),
                    }
                };
                for raw in contacts {
                    local.push((a.body, a.node, Some((b.body, b.node)), raw));
                }
            }
            if asleep(a.body) {
                return local;
            }
            for (fixed, fbox) in self.statics.iter().zip(&static_boxes) {
                // Midphase cull: the shape's own AABB against the fixed
                // shape's (a long hull's node ball reaches metres past its
                // thin box; the box is what can actually touch).
                if fbox.is_some_and(|b| !overlaps(a.bounds, b, a.margin)) {
                    continue;
                }
                for raw in narrow::with_static((a.pose, &a.shape), fixed, a.margin) {
                    local.push((a.body, a.node, None, raw));
                }
            }
            if let Some(ground) = &self.ground {
                // Midphase cull by the shape's own AABB: its centre's estimated
                // distance to the ground (under-reading by at most half, as in
                // `contacts_kept`'s own rejection) against its half-diagonal —
                // airborne hulls of a sprawled body skip the ground sampling.
                let centre = 0.5 * (a.bounds.0 + a.bounds.1);
                let halfdiag = 0.5 * (a.bounds.1 - a.bounds.0).length();
                let near = super::ground::estimate(&**ground, centre)
                    .is_some_and(|e| e * 0.5 <= halfdiag + a.margin);
                if near {
                    let had = bumps.get(&(a.body, a.node)).map_or(&[][..], Vec::as_slice);
                    let kept = |p: DVec3| {
                        let local_p = a.pose.rotation.conjugate() * (p - a.pose.position);
                        (had.iter())
                            .find(|(at, _)| (*at - local_p).length() < SAME_BUMP)
                            .map(|&(_, inset)| inset)
                    };
                    let shape = &a.shape;
                    for raw in contacts_kept(&**ground, a.pose, shape, a.margin, &kept) {
                        local.push((a.body, a.node, None, raw));
                    }
                }
            }
            local
        };
        let chunks: Vec<Vec<Found>> = if items.len() >= 8 {
            items.par_iter().enumerate().map(one).collect()
        } else {
            items.iter().enumerate().map(one).collect()
        };
        for local in chunks {
            found.extend(local);
        }

        found
    }
}
