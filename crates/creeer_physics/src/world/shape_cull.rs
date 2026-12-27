//! Conservative per-shape and per-body AABB culling used by [`super::detect`].
//!
//! Every filter here is strictly conservative (zero false negatives) and
//! emits candidate pairs in exact ascending `(i, j)` order so contact order
//! and solver pins stay bit-identical to the exhaustive `O(N*M)` check.

use super::Body;
use super::detect::Item;
use super::shape::{Pose, Shape, StaticShape};
pub(super) use super::shape_bvh::{BoxBounds, ShapeBvh};
use creeer_math::glam::{DMat3, DVec3};

/// Bodies with at least this many shapes get a union AABB check against other
/// bodies, statics, and ground.
pub(super) const MULTI_THRESHOLD: usize = 4;

/// Bodies with at least this many shapes get a flat deterministic BVH for
/// body-body (and multi-node self) shape-pair queries.
pub(super) const BVH_THRESHOLD: usize = 16;

/// Whether two AABBs overlap when grown by `margin` (m).
#[inline]
pub(super) fn overlaps(a: (DVec3, DVec3), b: (DVec3, DVec3), margin: f64) -> bool {
    (a.0.x - margin <= b.1.x && b.0.x - margin <= a.1.x)
        && (a.0.y - margin <= b.1.y && b.0.y - margin <= a.1.y)
        && (a.0.z - margin <= b.1.z && b.0.z - margin <= a.1.z)
}

/// A shape's world AABB and its local bounding ball `(local_centre, local_radius)`
/// computed in a single pass over hull vertices (replaces separate `ball`,
/// `shape_bounds`, and `contacts_kept` scans).
pub(super) fn shape_bounds_and_ball(
    shape: &Shape,
    pose: &Pose,
    need_ball: bool,
) -> ((DVec3, DVec3), (DVec3, f64)) {
    match shape {
        Shape::Sphere { radius } => {
            let r = DVec3::splat(*radius);
            (
                (pose.position - r, pose.position + r),
                (DVec3::ZERO, *radius),
            )
        }
        Shape::Box { half } => {
            let e = DMat3::from_quat(pose.rotation).abs() * *half;
            (
                (pose.position - e, pose.position + e),
                (DVec3::ZERO, half.length()),
            )
        }
        Shape::Hull(hull) => {
            let (mut wlo, mut whi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
            let (mut llo, mut lhi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
            let r = DMat3::from_quat(pose.rotation);
            for &v in hull.vertices() {
                llo = llo.min(v);
                lhi = lhi.max(v);
                let p = pose.position + r * v;
                wlo = wlo.min(p);
                whi = whi.max(p);
            }
            let local_c = 0.5 * (llo + lhi);
            let local_r = if need_ball {
                hull.vertices()
                    .iter()
                    .map(|&v| (v - local_c).length())
                    .fold(0.0, f64::max)
            } else {
                0.5 * (lhi - llo).length()
            };
            ((wlo, whi), (local_c, local_r))
        }
    }
}

/// A fixed shape's world AABB (plane: none, it is never culled).
pub(super) fn static_bounds(fixed: &StaticShape) -> Option<(DVec3, DVec3)> {
    match fixed {
        StaticShape::Plane { .. } => None,
        StaticShape::Box {
            center,
            rotation,
            half,
        } => {
            let e = DMat3::from_quat(*rotation).abs() * *half;
            Some((*center - e, *center + e))
        }
        StaticShape::Cylinder {
            center,
            rotation,
            radius,
            length,
        } => {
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

/// Returns a mask indicating which bodies should be emitted into `detect`'s
/// `items`. Every awake body is kept; a sleeping body is kept only if at least
/// one awake body's conservative AABB overlaps its conservative AABB.
pub(super) fn active_bodies(
    bodies: &[Body],
    in_step: impl Fn(usize) -> bool,
    dt: f64,
    skin: f64,
) -> Vec<bool> {
    let mut keep = vec![false; bodies.len()];
    let mut awake: Vec<BoxBounds> = Vec::new();
    let mut asleep: Vec<(usize, BoxBounds)> = Vec::new();
    for (b, body) in bodies.iter().enumerate() {
        if !in_step(b) || body.shapes.is_empty() {
            continue;
        }
        let s = &body.structure;
        let mut bb = BoxBounds::EMPTY;
        if !body.sleep.asleep {
            keep[b] = true;
            let spins = super::turn::HeldSpins::of(s);
            for &(node, ref shape) in &body.shapes {
                let r = shape.bounding_radius();
                let speed = spins.sweep(s, node, r);
                let e = DVec3::splat(r + skin + 2.0 * speed * dt);
                let p = s.position[node];
                bb = bb.union(BoxBounds {
                    lo: p - e,
                    hi: p + e,
                });
            }
            awake.push(BoxBounds::expanded((bb.lo, bb.hi), 0.0));
        } else {
            // Sleeping bodies have zero velocity and spin; their margin is `skin`.
            for &(node, ref shape) in &body.shapes {
                let e = DVec3::splat(shape.bounding_radius());
                let p = s.position[node];
                bb = bb.union(BoxBounds {
                    lo: p - e,
                    hi: p + e,
                });
            }
            asleep.push((b, BoxBounds::expanded((bb.lo, bb.hi), skin)));
        }
    }
    if !awake.is_empty() {
        for (sb, sbox) in asleep {
            if awake.iter().any(|abox| abox.overlaps_raw(sbox)) {
                keep[sb] = true;
            }
        }
    }
    keep
}

/// Per-body union bounds built once per `detect` call for multi-shape bodies.
pub(super) struct BodySummary {
    pub raw_union: (DVec3, DVec3),
    pub max_margin: f64,
    pub shape_count: usize,
    pub ground_near: bool,
}

/// Counts of narrowphase/midphase checks performed vs skipped during a `detect` call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct CullStats {
    pub body_pair_candidates: usize,
    pub same_single_node_skipped: usize,
    pub surf_caches_built: usize,
    pub surf_caches_skipped: usize,
    pub ground_body_culled: usize,
    pub ground_shapes_tested: usize,
    pub ground_shapes_culled: usize,
    pub static_body_culled: usize,
    pub static_shapes_tested: usize,
    pub static_shapes_culled: usize,
}

#[inline]
fn pair_passes(
    items: &[Item],
    bodies: &[Body],
    unjoined: &[(usize, usize)],
    meet_within: &impl Fn(&Item, &Item) -> bool,
    i: usize,
    j: usize,
) -> bool {
    let (a, b) = (&items[i], &items[j]);
    if (bodies[a.body].sleep.asleep && bodies[b.body].sleep.asleep)
        || (a.body == b.body && !meet_within(a, b))
        || (!unjoined.is_empty()
            && unjoined
                .binary_search(&(a.body.min(b.body), a.body.max(b.body)))
                .is_ok())
        || (a.pose.position - b.pose.position).length() > a.reach + b.reach
    {
        return false;
    }
    overlaps(a.bounds, b.bounds, a.margin + b.margin)
}

/// Computes `partners` where `partners[i]` contains every item index `j > i`
/// (strictly ascending) passing all exact `detect` broadphase filters.
pub(super) fn candidate_pairs(
    items: &[Item],
    bodies: &[Body],
    unjoined: &[(usize, usize)],
    meet_within: &impl Fn(&Item, &Item) -> bool,
    stats: &mut CullStats,
) -> Vec<Vec<usize>> {
    let n = items.len();
    let mut partners: Vec<Vec<usize>> = (0..n).map(|_| Vec::new()).collect();
    if n < 2 {
        return partners;
    }
    let mut per_body: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut body_slot = vec![usize::MAX; bodies.len()];
    for (i, it) in items.iter().enumerate() {
        let slot = body_slot[it.body];
        if slot == usize::MAX {
            body_slot[it.body] = per_body.len();
            per_body.push((it.body, vec![i]));
        } else {
            per_body[slot].1.push(i);
        }
    }
    if per_body
        .iter()
        .all(|(_, idxs)| idxs.len() < MULTI_THRESHOLD)
    {
        for (i, a) in items.iter().enumerate() {
            for (kb, b) in items[i + 1..].iter().enumerate() {
                if b.pose.position.x - b.reach > a.pose.position.x + a.reach {
                    break;
                }
                let j = i + 1 + kb;
                if a.body == b.body && bodies[a.body].structure.node_count() == 1 {
                    stats.same_single_node_skipped += 1;
                    continue;
                }
                if pair_passes(items, bodies, unjoined, meet_within, i, j) {
                    partners[i].push(j);
                    stats.body_pair_candidates += 1;
                }
            }
        }
        return partners;
    }
    let mut single: Vec<usize> = Vec::new();
    let mut multi: Vec<(usize, BoxBounds, &[usize], Option<ShapeBvh>)> = Vec::new();
    for &(b, ref idxs) in &per_body {
        if idxs.len() >= MULTI_THRESHOLD {
            let union = idxs.iter().fold(BoxBounds::EMPTY, |acc, &i| {
                acc.union(BoxBounds::expanded(items[i].bounds, items[i].margin))
            });
            let bvh = (idxs.len() >= BVH_THRESHOLD).then(|| ShapeBvh::build(items, idxs));
            multi.push((b, union, idxs.as_slice(), bvh));
        } else {
            single.extend_from_slice(idxs);
        }
    }
    single.sort_unstable();
    let mut push_pair = |a: usize, b: usize| {
        let (lo, hi) = (a.min(b), a.max(b));
        if pair_passes(items, bodies, unjoined, meet_within, lo, hi) {
            partners[lo].push(hi);
            stats.body_pair_candidates += 1;
        }
    };
    let joined = |a: usize, b: usize| {
        !unjoined.is_empty() && unjoined.binary_search(&(a.min(b), a.max(b))).is_ok()
    };
    for (p, &i) in single.iter().enumerate() {
        let a = &items[i];
        for &j in &single[p + 1..] {
            if items[j].pose.position.x - items[j].reach > a.pose.position.x + a.reach {
                break;
            }
            if a.body == items[j].body && bodies[a.body].structure.node_count() == 1 {
                stats.same_single_node_skipped += 1;
                continue;
            }
            push_pair(i, j);
        }
    }
    let mut hits = Vec::new();
    for &si in &single {
        let s = &items[si];
        let sbox = BoxBounds::expanded(s.bounds, s.margin);
        let s_asleep = bodies[s.body].sleep.asleep;
        for &(mb, mbox, midxs, ref mbvh) in &multi {
            if (s_asleep && bodies[mb].sleep.asleep)
                || !sbox.overlaps_raw(mbox)
                || joined(s.body, mb)
            {
                continue;
            }
            match mbvh {
                Some(bvh) => {
                    hits.clear();
                    bvh.query_box(sbox, &mut hits);
                    hits.iter().for_each(|&mi| push_pair(si, mi));
                }
                None => midxs.iter().for_each(|&mi| push_pair(si, mi)),
            }
        }
    }
    for (p, &(ba, abox, aidxs, ref abvh)) in multi.iter().enumerate() {
        let a_asleep = bodies[ba].sleep.asleep;
        if bodies[ba].structure.node_count() == 1 {
            stats.same_single_node_skipped += aidxs.len() * aidxs.len().saturating_sub(1) / 2;
        } else if !a_asleep {
            match abvh {
                Some(bvh) => bvh.query_self(&mut push_pair),
                None => {
                    for (ka, &i) in aidxs.iter().enumerate() {
                        aidxs[ka + 1..].iter().for_each(|&j| push_pair(i, j));
                    }
                }
            }
        }
        for &(bb, bbox, bidxs, ref bbvh) in &multi[p + 1..] {
            if (a_asleep && bodies[bb].sleep.asleep) || !abox.overlaps_raw(bbox) || joined(ba, bb) {
                continue;
            }
            match (abvh, bbvh) {
                (Some(ta), Some(tb)) => ta.query_bvh(tb, &mut push_pair),
                (Some(ta), None) => {
                    for &bi in bidxs {
                        hits.clear();
                        let q = BoxBounds::expanded(items[bi].bounds, items[bi].margin);
                        ta.query_box(q, &mut hits);
                        hits.iter().for_each(|&ai| push_pair(ai, bi));
                    }
                }
                (None, Some(tb)) => {
                    for &ai in aidxs {
                        hits.clear();
                        let q = BoxBounds::expanded(items[ai].bounds, items[ai].margin);
                        tb.query_box(q, &mut hits);
                        hits.iter().for_each(|&bi| push_pair(ai, bi));
                    }
                }
                (None, None) => {
                    for &ai in aidxs {
                        bidxs.iter().for_each(|&bi| push_pair(ai, bi));
                    }
                }
            }
        }
    }
    for list in &mut partners {
        if list.len() > 1 {
            list.sort_unstable();
        }
    }
    partners
}
