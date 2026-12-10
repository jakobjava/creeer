//! Structures falling apart (G2.5, ADR-0033): a structure whose broken members or joints leave
//! pieces no longer held together becomes one body per piece, each as it is (moving, bent,
//! loaded), so the pieces fall, collide with each other and rest as bodies do (one body's shapes
//! never collide with each other).

use super::hull::Hull;
use super::shape::Shape;
use super::{Body, World};
use crate::structure::{NodeId, Structure};
use creeer_math::glam::DVec3;
use std::sync::Arc;

/// One body that came apart: its index before, each piece's body index with the elements
/// it kept (their indices in the body before), the first piece in the body's own place, and
/// where every kept node went (its node before, its piece's body, its node there): whoever
/// holds a node of the body as it was (the hands, in the server) must follow it to its piece.
pub type Apart = (
    usize,
    Vec<(usize, Vec<usize>)>,
    Vec<(NodeId, usize, NodeId)>,
);

impl World {
    /// Splits every structure that has come apart into one body per piece (`Structure::pieces`),
    /// and returns what came apart. Pieces that are only nodes held fast with nothing on them (a
    /// pulled post's ground) are dropped. What the world kept of the last step for those bodies
    /// is renumbered (joints) or dropped (friction anchors, contacts: found again next step).
    pub fn fall_apart(&mut self) -> Vec<Apart> {
        let mut out = Vec::new();
        for i in 0..self.bodies.len() {
            let s = &mut self.bodies[i].structure;
            // Only where something broke or was cut through (G2.6: a cut member breaks nothing).
            let cut = std::mem::take(&mut s.cut);
            if s.element_count() == 0 || (s.elements_broken() == 0 && !cut) {
                continue;
            }
            let pieces = s.pieces();
            if pieces.len() < 2 {
                continue;
            }
            let cuts = cut_pairs(s, &pieces);
            let old = self.bodies[i].clone();
            let mut moved: Vec<(NodeId, usize, NodeId)> = Vec::new();
            let mut kept_pieces = Vec::new();
            for nodes in &pieces {
                let (structure, kept) = old.structure.piece(nodes);
                let fixed = (0..structure.node_count()).all(|n| structure.held_fast(n));
                if structure.element_count() == 0 && fixed {
                    continue;
                }
                let local = |n: NodeId| nodes.binary_search(&n).ok();
                let shapes = (old.shapes.iter())
                    .filter_map(|(n, s)| local(*n).map(|m| (m, s.clone())))
                    .collect();
                let mut body = Body::new(structure, shapes, self.dt);
                body.friction = old.friction;
                body.restitution = old.restitution;
                body.surface = old.surface;
                let at = if kept_pieces.is_empty() {
                    self.bodies[i] = body;
                    i
                } else {
                    self.add(body)
                };
                // A piece goes on as the body was: what its contacts hold is the motion's.
                self.bodies[at].born = old.born;
                for (k, &n) in nodes.iter().enumerate() {
                    moved.push((n, at, k));
                }
                kept_pieces.push((at, kept));
            }
            // A member cut through keeps the hulls of the member as it was (each end's hull
            // reaching the old midpoint) unless they are clipped at the cut where the pieces
            // are made (`recut`): past the face on one side, missing on the other.
            for &(a, m, n, b) in &cuts {
                let Some(rc) = recut(&old.structure, &old.shapes, a, m, n, b) else {
                    continue;
                };
                let replace =
                    |body: &mut Body, old_node: NodeId, arc: &Arc<Hull>, shape: &Shape| {
                        let Some(&(_, at, local)) = moved.iter().find(|x| x.0 == old_node) else {
                            return;
                        };
                        let _ = at;
                        for (nd, sh) in &mut body.shapes {
                            if *nd == local
                                && let Shape::Hull(h) = sh
                                && Arc::ptr_eq(h, arc)
                            {
                                *sh = shape.clone();
                            }
                        }
                    };
                if let Some(&(_, at, _)) = moved.iter().find(|x| x.0 == a) {
                    let body = &mut self.bodies[at];
                    replace(body, a, &rc.a_arc, &rc.a_shape);
                }
                if let Some(&(_, at, _)) = moved.iter().find(|x| x.0 == b) {
                    let body = &mut self.bodies[at];
                    replace(body, b, &rc.b_arc, &rc.b_shape);
                }
                if let Some((node, shape)) = &rc.extra
                    && let Some(&(_, at, local)) = moved.iter().find(|x| x.0 == *node)
                {
                    self.bodies[at].shapes.push((local, shape.clone()));
                }
            }
            self.forget_nodes_of(i, &moved);
            out.push((i, kept_pieces, moved));
        }
        out
    }

    /// Body `i`'s nodes have moved (old node, new body, new node): its joints follow them, its
    /// friction anchors and the last step's contacts and energies are dropped.
    fn forget_nodes_of(&mut self, i: usize, moved: &[(NodeId, usize, NodeId)]) {
        let to = |n: NodeId| moved.iter().find(|m| m.0 == n).map(|m| (m.1, m.2));
        // A joint to a node dropped with its piece goes with it.
        self.joints.retain(|j| {
            [Some(j.a), j.b]
                .into_iter()
                .flatten()
                .all(|(b, n)| b != i || to(n).is_some())
        });
        for j in &mut self.joints {
            for side in [Some(&mut j.a), j.b.as_mut()].into_iter().flatten() {
                if side.0 == i
                    && let Some(new) = to(side.1)
                {
                    *side = new;
                }
            }
        }
        // Grips and struts on a node follow it to its piece, as joints do; on a node dropped
        // with its piece they go (their point has ceased to be part of any body).
        let follow = |(b, n): (usize, NodeId)| {
            if b != i { Some((b, n)) } else { to(n) }
        };
        self.grips.retain_mut(|g| match follow(g.a) {
            Some(a) => {
                g.a = a;
                true
            }
            None => false,
        });
        self.struts.retain_mut(|s| {
            let Some(a) = follow(s.a) else { return false };
            s.a = a;
            match s.b {
                Some(b) => follow(b).map(|b| s.b = Some(b)).is_some(),
                None => true,
            }
        });
        let touches = |side: Option<(usize, NodeId)>| side.is_some_and(|(b, _)| b == i);
        self.anchors.retain(|a| a.a.0 != i && !touches(a.b));
        self.left
            .energies
            .retain(|((a, b), _)| !touches(*a) && !touches(*b));
        self.contacts.clear();
        self.groups.clear();
    }
}

impl Body {
    /// After `Structure::cut_at` on this body, its cut member's hulls are clipped at the cut
    /// (`a`–`m` and `n`–`b` the two halves it made): each piece of the member collides only
    /// with its own wood, though they stay one body held by other members. `fall_apart` does
    /// the same where the pieces come apart, so this is for a cut that holds together.
    pub fn recut_shapes(&mut self, a: NodeId, m: NodeId, n: NodeId, b: NodeId) {
        let Some(rc) = recut(&self.structure, &self.shapes, a, m, n, b) else {
            return;
        };
        for (node, shape) in &mut self.shapes {
            if *node == a
                && let Shape::Hull(h) = shape
                && Arc::ptr_eq(h, &rc.a_arc)
            {
                *shape = rc.a_shape.clone();
            }
            if *node == b
                && let Shape::Hull(h) = shape
                && Arc::ptr_eq(h, &rc.b_arc)
            {
                *shape = rc.b_shape.clone();
            }
        }
        if let Some(extra) = rc.extra {
            self.shapes.push(extra);
        }
    }
}

/// Where a member was cut through (`Structure::cut_at` leaves a coincident pair of nodes, the
/// cut's two faces, in different pieces, each at an end of its half of the member):
/// `(a, m, n, b)`, a to the first face and the second face on to b.
fn cut_pairs(s: &Structure, pieces: &[Vec<NodeId>]) -> Vec<(NodeId, NodeId, NodeId, NodeId)> {
    let mut piece_of = vec![usize::MAX; s.node_count()];
    for (k, piece) in pieces.iter().enumerate() {
        for &node in piece {
            piece_of[node] = k;
        }
    }
    // Coincident faces are neighbours once the nodes are sorted by where they stand, so
    // the search costs O(n log n) however large the structure: an all-pairs scan cost
    // O(n²) in exactly the tick a collapse comes apart into many pieces.
    let mut order: Vec<NodeId> = (0..s.node_count()).collect();
    order.sort_by(|&x, &y| {
        let (pa, pb) = (s.position[x], s.position[y]);
        pa.x.total_cmp(&pb.x)
            .then(pa.y.total_cmp(&pb.y))
            .then(pa.z.total_cmp(&pb.z))
    });
    let mut out = Vec::new();
    for w in order.windows(2) {
        let (x, y) = (w[0], w[1]);
        if piece_of[x] == piece_of[y] || s.position[x] != s.position[y] {
            continue;
        }
        for (m, n) in [(x, y), (y, x)] {
            let (Some(first), Some(second)) = (
                s.elements
                    .iter()
                    .find(|e| !e.broken && !e.is_joint() && e.b == m),
                s.elements
                    .iter()
                    .find(|e| !e.broken && !e.is_joint() && e.a == n),
            ) else {
                continue;
            };
            let (a, b) = (first.a, second.b);
            if a == b || piece_of[a] != piece_of[m] || piece_of[n] != piece_of[b] {
                continue;
            }
            let (d1, d2) = (s.position[m] - s.position[a], s.position[b] - s.position[n]);
            if d1.length_squared() == 0.0
                || d2.length_squared() == 0.0
                || d1.normalize().dot(d2.normalize()) < 0.5
            {
                continue;
            }
            out.push((a, m, n, b));
            break;
        }
    }
    out
}

/// What a cut member's two end hulls become clipped at the cut plane through `m` (the pieces'
/// shapes as they were, by their hulls), and the piece of the member between the cut and the
/// nearer old midpoint, on the cut node of the piece it belongs to (none cut at the midpoint).
struct Recut {
    a_arc: Arc<Hull>,
    a_shape: Shape,
    b_arc: Arc<Hull>,
    b_shape: Shape,
    extra: Option<(NodeId, Shape)>,
}

#[allow(clippy::cast_precision_loss)] // a hull's handful of corners
fn recut(
    s: &Structure,
    shapes: &[(NodeId, Shape)],
    a: NodeId,
    m: NodeId,
    n: NodeId,
    b: NodeId,
) -> Option<Recut> {
    let axis = s.position[b] - s.position[a];
    let len = axis.length();
    if len == 0.0 {
        return None;
    }
    let axis = axis / len;
    // The hull at `node` reaching from `a` towards `b`: its own half of the member, whose
    // middle stands a quarter of the way along from its end (three quarters from `a` at
    // `b`). At a framed junction another member's hull at the same node can fall in the
    // same along-range, so the hull nearest its expected station is the cut one's.
    let half_at = |node: NodeId, lo: f64, hi: f64, target: f64| {
        shapes
            .iter()
            .filter_map(|(nd, shape)| {
                let Shape::Hull(hull) = shape else {
                    return None;
                };
                if *nd != node {
                    return None;
                }
                let middle = hull
                    .vertices()
                    .iter()
                    .map(|v| s.position[node] + s.orientation[node] * *v)
                    .sum::<DVec3>()
                    / hull.vertices().len() as f64;
                let along = (middle - s.position[a]).dot(axis) / len;
                (lo..hi)
                    .contains(&along)
                    .then(|| (hull.clone(), (along - target).abs()))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(hull, _)| hull)
    };
    let a_hull = half_at(a, 0.05, 0.6, 0.25)?;
    let b_hull = half_at(b, 0.4, 0.98, 0.75)?;
    // The cut plane in each end node's frame: through the cut face, across the member.
    let plane = |node: NodeId| {
        let q = s.orientation[node].conjugate();
        (q * (s.position[m] - s.position[node]), q * axis)
    };
    let (pt_a, axis_a) = plane(a);
    let (pt_b, axis_b) = plane(b);
    let a_shape = hull_shape(&clip_points(&a_hull, pt_a, axis_a, true))
        .unwrap_or_else(|| Shape::Hull(a_hull.clone()));
    let b_shape = hull_shape(&clip_points(&b_hull, pt_b, axis_b, false))
        .unwrap_or_else(|| Shape::Hull(b_hull.clone()));
    let at = (s.position[m] - s.position[a]).dot(axis) / len;
    // Between the cut and the old midpoint the wood belongs to the far piece before the
    // midpoint and to the near piece after it: that part of the other end's hull, on the
    // cut node of its piece (the two faces stand together, turned alike).
    let extra = if at < 0.5 {
        let moved: Vec<DVec3> = clip_points(&a_hull, pt_a, axis_a, false)
            .iter()
            .map(|p| {
                s.orientation[n].conjugate()
                    * (s.position[a] + s.orientation[a] * *p - s.position[n])
            })
            .collect();
        hull_shape(&moved).map(|shape| (n, shape))
    } else if at > 0.5 {
        let moved: Vec<DVec3> = clip_points(&b_hull, pt_b, axis_b, true)
            .iter()
            .map(|p| {
                s.orientation[m].conjugate()
                    * (s.position[b] + s.orientation[b] * *p - s.position[m])
            })
            .collect();
        hull_shape(&moved).map(|shape| (m, shape))
    } else {
        None
    };
    Some(Recut {
        a_arc: a_hull,
        a_shape,
        b_arc: b_hull,
        b_shape,
        extra,
    })
}

/// The hull's points on one side of a plane (its corners there and where its edges cross it).
fn clip_points(hull: &Hull, at: DVec3, normal: DVec3, before: bool) -> Vec<DVec3> {
    let signed = |p: &DVec3| normal.dot(*p - at);
    let mut points: Vec<DVec3> = hull
        .vertices()
        .iter()
        .copied()
        .filter(|p| {
            if before {
                signed(p) <= 0.0
            } else {
                signed(p) >= 0.0
            }
        })
        .collect();
    for edge in hull.edges() {
        let (p, q) = (hull.vertices()[edge.ends[0]], hull.vertices()[edge.ends[1]]);
        let (vp, vq) = (signed(&p), signed(&q));
        if vp * vq < 0.0 {
            points.push(p + (q - p) * (vp / (vp - vq)));
        }
    }
    points
}

/// A hull of `points` in the frame they stand in (none where they enclose nothing).
fn hull_shape(points: &[DVec3]) -> Option<Shape> {
    let (hull, centroid) = Hull::new(points).ok()?;
    Some(Shape::Hull(Arc::new(hull.about(-centroid))))
}
