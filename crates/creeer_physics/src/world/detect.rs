//! Finding contacts: conservative body/shape AABB & BVH culling, then exact shape pairs.

use super::anchor::SAME_BUMP;
use super::detect_seen::{Local, Seen};
use super::ground::contacts_kept_near;
use super::shape::{Pose, RawContact, Shape};
use super::shape_cull::{
    BodySummary, BoxBounds, CullStats, MULTI_THRESHOLD, active_bodies, candidate_pairs, overlaps,
    shape_bounds_and_ball, static_bounds,
};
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
    /// Which of the body's shapes it is.
    pub nth: usize,
    pub shape: Shape,
    pub pose: Pose,
    /// Bounding radius plus the speculative margin.
    pub(super) reach: f64,
    pub(super) margin: f64,
    /// A ball about the shape's middle in its node's frame (`local_centre`, `local_radius`).
    pub(super) middle: (DVec3, f64),
    /// The shape's world AABB (lo, hi; m).
    pub(super) bounds: (DVec3, DVec3),
}

/// How far apart (m) two shapes of one body lie in its rest shape at least, to meet each other
/// (`World::meet_within`): a member's prisms on fastened nodes lie a few millimetres apart.
const REST_APART: f64 = 0.01;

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
        let keep = active_bodies(&self.bodies, |b| self.in_step(b), self.dt, SKIN);
        let mut items = Vec::new();
        for (b, body) in self.bodies.iter().enumerate() {
            // (A step restricted to some bodies meets no others: its groups were found
            // closed against them at the step's start, `turn.rs`; sleeping bodies with
            // no awake body within reach cannot produce any contacts.)
            if !keep[b] {
                continue;
            }
            let s = &body.structure;
            // Shapes of a body on several nodes may meet each other (`meet_within`).
            let many = s.node_count() > 1;
            let spins = super::turn::HeldSpins::of(s);
            let exact_ball = many || body.shapes.len() > 8;
            for (nth, (node, shape)) in body.shapes.iter().enumerate() {
                let node = *node;
                let radius = shape.bounding_radius();
                let pose = Pose {
                    position: s.position[node],
                    rotation: s.orientation[node],
                };
                // Single pass over vertices for both world AABB and local bounding ball.
                let (bounds, middle) = shape_bounds_and_ball(shape, &pose, exact_ball);
                // Exact rigid-body speed bound for shapes offset from their node
                // on a large single-node compound body (>8 hulls, e.g. a crown):
                // linear + ω × r_centre + |ω|·r_local avoids inflated margins.
                let speed = if !many && body.shapes.len() > 8 {
                    let (local_c, local_r) = middle;
                    let world_c = s.orientation[node] * local_c;
                    (s.velocity[node] + s.angular_velocity[node].cross(world_c)).length()
                        + s.angular_velocity[node].length() * local_r
                } else {
                    spins.sweep(s, node, radius)
                };
                // Far enough to meet anything this body could reach in this step, twice over.
                let margin = SKIN + 2.0 * speed * self.dt;
                items.push(Item {
                    body: b,
                    node,
                    nth,
                    shape: shape.clone(),
                    bounds,
                    pose,
                    reach: radius + margin,
                    margin,
                    middle,
                });
            }
        }
        items
    }

    fn body_summaries(&self, items: &[Item], stats: &mut CullStats) -> Vec<BodySummary> {
        let mut summaries: Vec<BodySummary> = (0..self.bodies.len())
            .map(|_| BodySummary {
                raw_union: (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                max_margin: 0.0,
                shape_count: 0,
                ground_near: true,
            })
            .collect();
        for it in items {
            let s = &mut summaries[it.body];
            s.raw_union.0 = s.raw_union.0.min(it.bounds.0);
            s.raw_union.1 = s.raw_union.1.max(it.bounds.1);
            s.max_margin = s.max_margin.max(it.margin);
            s.shape_count += 1;
        }
        if let Some(ground) = &self.ground {
            for (b, s) in summaries.iter_mut().enumerate() {
                if s.shape_count >= MULTI_THRESHOLD && !self.bodies[b].sleep.asleep {
                    let bb = BoxBounds {
                        lo: s.raw_union.0,
                        hi: s.raw_union.1,
                    };
                    let near = super::ground::estimate(&**ground, bb.center())
                        .is_some_and(|e| e * 0.5 <= bb.half_diag() + s.max_margin);
                    s.ground_near = near;
                    if !near {
                        stats.ground_body_culled += s.shape_count;
                    }
                }
            }
        }
        summaries
    }

    /// Contacts at the start of the step, as (body A, node A, body and node B or fixed,
    /// geometry), with narrowphase/midphase cull counts.
    #[cfg(test)]
    pub(super) fn detect_with_stats(&self) -> (Vec<Found>, CullStats) {
        let (seen, stats) = self.detect(None);
        (seen.into_contacts(), stats)
    }

    /// The contacts of every shape; `before`: what a pass found with nothing moved since.
    pub(super) fn detect(&self, before: Option<&Seen>) -> (Seen, CullStats) {
        let before = before.map(Seen::by_shape).unwrap_or_default();
        let mut stats = CullStats::default();
        let mut items = self.items();
        // Sort and sweep order preserved for exact contact determinism.
        items.sort_by(|a, b| {
            (a.pose.position.x - a.reach)
                .total_cmp(&(b.pose.position.x - b.reach))
                .then(a.body.cmp(&b.body))
                .then(a.node.cmp(&b.node))
        });
        let summaries = self.body_summaries(&items, &mut stats);
        let asleep = |body: usize| self.bodies[body].sleep.asleep;
        let unjoined = self.unjoined_pairs();
        let free = self.free_motion();
        let static_boxes: Vec<Option<(DVec3, DVec3)>> =
            self.statics.iter().map(static_bounds).collect();
        let bumps = super::anchor::bumps(&self.anchors);
        let partners = candidate_pairs(
            &items,
            &self.bodies,
            &unjoined,
            &|a, b| self.meet_within(a, b),
            &mut stats,
        );
        // Only build `SurfCache` (`Placed`) for hull items that enter at least one
        // hull-hull candidate pair (0 built on terrain-only compounds).
        let mut need_surf = vec![false; items.len()];
        for (i, list) in partners.iter().enumerate() {
            if matches!(items[i].shape, Shape::Hull(_)) {
                for &j in list {
                    if matches!(items[j].shape, Shape::Hull(_)) {
                        need_surf[i] = true;
                        need_surf[j] = true;
                    }
                }
            }
        }
        for (it, &want) in items.iter().zip(&need_surf) {
            if matches!(it.shape, Shape::Hull(_)) {
                if want {
                    stats.surf_caches_built += 1;
                } else {
                    stats.surf_caches_skipped += 1;
                }
            }
        }
        let surfs = super::hull_sat::surf_caches_masked(&items, &need_surf);
        let one = |(i, a): (usize, &Item)| {
            let mut local = Local::default();
            let seen = before.get(&(a.body, a.nth));
            let mut st_tested = 0usize;
            let mut st_culled = 0usize;
            let mut gr_tested = 0usize;
            let mut gr_culled = 0usize;
            for &j in &partners[i] {
                let b = &items[j];
                let key = (b.body, b.nth);
                if let Some(again) = seen.and_then(|s| s.with(key)) {
                    local.found.extend_from_slice(again);
                    local.pairs.push((key, local.found.len()));
                    continue;
                }
                let margin = a.margin + b.margin;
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
                    (local.found).push((a.body, a.node, Some((b.body, b.node)), raw));
                }
                local.pairs.push((key, local.found.len()));
            }
            if asleep(a.body) {
                return (local, st_tested, st_culled, gr_tested, gr_culled);
            }
            local.fixed = true;
            if let Some(again) = seen.and_then(|s| s.with_fixed()) {
                local.found.extend_from_slice(again);
                return (local, st_tested, st_culled, gr_tested, gr_culled);
            }
            let sum = &summaries[a.body];
            for (fixed, fbox) in self.statics.iter().zip(&static_boxes) {
                if sum.shape_count >= MULTI_THRESHOLD
                    && fbox.is_some_and(|b| !overlaps(sum.raw_union, b, sum.max_margin))
                {
                    st_culled += 1;
                    continue;
                }
                if fbox.is_some_and(|b| !overlaps(a.bounds, b, a.margin)) {
                    st_culled += 1;
                    continue;
                }
                st_tested += 1;
                for raw in narrow::with_static((a.pose, &a.shape), fixed, a.margin) {
                    local.found.push((a.body, a.node, None, raw));
                }
            }
            if let Some(ground) = &self.ground {
                if !sum.ground_near {
                    return (local, st_tested, st_culled, gr_tested, gr_culled);
                }
                // Reuse the shape's local bounding ball (computed once in `items`)
                // so `contacts_kept_near` skips the duplicate vertex scan and `estimate`.
                let world_c = a.pose.position + a.pose.rotation * a.middle.0;
                let near = super::ground::estimate(&**ground, world_c)
                    .is_some_and(|e| e * 0.5 <= a.middle.1 + a.margin);
                if near {
                    gr_tested += 1;
                    let had = bumps.get(&(a.body, a.node)).map_or(&[][..], Vec::as_slice);
                    let kept = |p: DVec3| {
                        let local_p = a.pose.rotation.conjugate() * (p - a.pose.position);
                        (had.iter())
                            .find(|(at, _)| (*at - local_p).length() < SAME_BUMP)
                            .map(|&(_, inset)| inset)
                    };
                    for raw in contacts_kept_near(&**ground, a.pose, &a.shape, a.margin, &kept) {
                        local.found.push((a.body, a.node, None, raw));
                    }
                } else {
                    gr_culled += 1;
                }
            }
            (local, st_tested, st_culled, gr_tested, gr_culled)
        };
        let chunks: Vec<_> = if items.len() >= 8 {
            items.par_iter().enumerate().map(one).collect()
        } else {
            items.iter().enumerate().map(one).collect()
        };
        let mut found = Vec::with_capacity(items.len());
        for (it, (local, st_t, st_c, gr_t, gr_c)) in items.iter().zip(chunks) {
            found.push(((it.body, it.nth), local));
            stats.static_shapes_tested += st_t;
            stats.static_shapes_culled += st_c;
            stats.ground_shapes_tested += gr_t;
            stats.ground_shapes_culled += gr_c;
        }
        (Seen(found), stats)
    }
}
