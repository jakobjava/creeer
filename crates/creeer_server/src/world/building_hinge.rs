//! A hinge (G3, ADR-0070 task 2): two parts that touch along a strip stay two bodies, joined by
//! a physics hinge whose axis is that strip's line, found from the contact between them (no axis
//! is written down anywhere). Its range is what the parts' own faces allow (ruling 2), found
//! once from their geometry, and the two bodies never collide with each other (ruling 1).

use super::*;
use crate::world::building::{NEAR, TOUCHING};
use creeer_building::fasteners::{Fastener, Kind};
use creeer_math::glam::DVec2;
use creeer_physics::structure::{ImplicitSolver, NodeId, Scheme};
use creeer_physics::world::joint::{Joint, Kind as JointKind};
use creeer_physics::world::narrow;
use creeer_physics::world::shape::RawContact;
use creeer_physics::world::{Touch, World};
use std::f64::consts::PI;

impl ServerWorld {
    /// Fastens part `x` to part `y` with a hinge `f` where they touch at `point`: both stay
    /// bodies, each with a node where the hinge is, joined by a hinge about the strip of their
    /// contact. Refused, the parts are set down where they rest (as a refused fastening).
    pub(in crate::world) fn hinge(
        &mut self,
        x: EntityId,
        y: EntityId,
        point: DVec3,
        f: &Fastener,
    ) -> Result<(), String> {
        let Kind::Hinge {
            friction,
            damping,
            strip,
        } = f.kind
        else {
            return Err(format!("fastener {} is no hinge", f.name));
        };
        if x == y {
            return Err("that is one part".into());
        }
        self.make_built(x)?;
        self.make_built(y)?;
        let joined = self.join_hinge(x, y, point, (friction, damping, strip));
        if joined.is_err() {
            self.hands_off(&[x, y]);
        }
        joined
    }

    /// The hinge joint itself, once both parts are structures of their own (see [`Self::hinge`]).
    fn join_hinge(
        &mut self,
        x: EntityId,
        y: EntityId,
        point: DVec3,
        (friction, damping, strip): (f64, f64, f64),
    ) -> Result<(), String> {
        let xi = self.index(x).ok_or("it is gone")?;
        let yi = self.index(y).ok_or("what it touches is gone")?;
        let contacts = pair_contacts(&self.world, xi, yi, TOUCHING);
        let (axis, reference) = hinge_axis(&contacts, point, strip)?;
        let count = |w: &Self, b: usize| w.world.bodies[b].structure.element_count();
        let (cx, cy) = (count(self, xi), count(self, yi));
        // The node each side hinges at: put in its member where the strip is (a joint's points
        // are carried on the rigid parts, so the node need not lie on the contact itself).
        let (nx, _, _) = self.node_at(x, point, 0..cx)?;
        let (ny, _, _) = self.node_at(y, point, 0..cy)?;
        // Their solvers are made for their new nodes before the joint joins them (joining resets
        // a solver's history, which must be the new one's).
        for (body, id) in [(xi, x), (yi, y)] {
            let n = count(self, body);
            let b = &mut self.world.bodies[body];
            b.solver = ImplicitSolver::new(&b.structure, Scheme::Newmark, DT, 1);
            if let Some(r) = self.building.built.get_mut(&id) {
                r.woods.resize(n, None);
            }
        }
        let range = swing_range(
            &self.world.bodies[xi].structure.position,
            &self.world.bodies[yi].structure.position,
            point,
            axis,
            reference,
        );
        let mut joint = Joint::new(
            &self.world,
            ((xi, nx), Some((yi, ny))),
            (point, axis, reference),
            JointKind::Hinge { range: Some(range) },
        );
        // Jointed bodies do not collide with each other (as in Bullet, PhysX and Jolt): the
        // range, from their faces, is what stops the swing.
        joint.collide = false;
        joint.friction = friction;
        joint.damping = damping;
        self.world.join(joint);
        Ok(())
    }
}

/// Contacts between bodies `xi` and `yi` within `margin` (m), keeping each
/// face patch's clipped overlap polygon corners instead of collapsing the
/// patch to its midpoint (as [`World::touching`] does). Non-patch contacts
/// stay single points, so genuinely point-touching shapes are still refused.
pub(in crate::world) fn pair_contacts(
    world: &World,
    xi: usize,
    yi: usize,
    margin: f64,
) -> Vec<Touch> {
    let (bx, by) = (&world.bodies[xi], &world.bodies[yi]);
    let (sx, sy) = (&bx.structure, &by.structure);
    let mut out = Vec::new();
    for (nx, shape_x) in &bx.shapes {
        let pose_x = narrow::pose(sx.position[*nx], sx.orientation[*nx]);
        for (ny, shape_y) in &by.shapes {
            let pose_y = narrow::pose(sy.position[*ny], sy.orientation[*ny]);
            let reach = shape_x.bounding_radius() + shape_y.bounding_radius() + margin;
            if (pose_y.position - pose_x.position).length() > reach {
                continue;
            }
            let raw = narrow::shapes((pose_x, shape_x), (pose_y, shape_y), margin);
            collect_patch_points(&raw, (yi, *ny), margin, &mut out);
        }
    }
    // Deduplicate shared seam corners from adjacent element hulls so internal
    // subdivision never skews the covariance of the physical contact patch.
    let mut unique: Vec<Touch> = Vec::with_capacity(out.len());
    for t in out {
        if !unique
            .iter()
            .any(|u| (u.point - t.point).length_squared() < 1e-12)
        {
            unique.push(t);
        }
    }
    unique
}

/// Expands 4-corner face patches in `raw` to their clipped pressing-polygon
/// corners on body B (within `margin`), leaving point/edge contacts single.
fn collect_patch_points(
    raw: &[RawContact],
    other: (usize, NodeId),
    margin: f64,
    out: &mut Vec<Touch>,
) {
    let mut corners: Vec<&RawContact> = Vec::with_capacity(4);
    for c in raw {
        let Some(v) = &c.patch else {
            let gap = c.gap();
            if gap < margin {
                out.push(Touch {
                    normal: c.normal,
                    gap,
                    point: c.point_b,
                    other: Some(other),
                });
            }
            continue;
        };
        corners.push(c);
        if v.index < 3 || corners.len() < 4 {
            continue;
        }
        let four = &corners[corners.len() - 4..];
        let a: [DVec3; 4] = std::array::from_fn(|k| four[k].point_a);
        let b: [DVec3; 4] = std::array::from_fn(|k| four[k].point_b);
        let (normal, offset) = (four[0].normal, four[0].offset());
        let lerp = |pts: [DVec3; 4], [s, t]: [f64; 2]| {
            pts[0] * ((1.0 - s) * (1.0 - t))
                + pts[1] * (s * (1.0 - t))
                + pts[2] * (s * t)
                + pts[3] * ((1.0 - s) * t)
        };
        for &uv in v.domain.points() {
            let (pa, pb) = (lerp(a, uv), lerp(b, uv));
            let gap = normal.dot(pa - pb) - offset;
            if gap < margin {
                out.push(Touch {
                    normal,
                    gap,
                    point: pb,
                    other: Some(other),
                });
            }
        }
        corners.clear();
    }
}

/// The hinge's axis and reference (unit, perpendicular) from the contacts between two bodies
/// near `point`: the axis is the line of their strip (the longest spread of the contact points,
/// by power iteration on their covariance), the reference the contact normal's part across it.
/// Refused where they touch at a point, or over an area no longer than `strip` times its width.
pub(in crate::world) fn hinge_axis(
    contacts: &[Touch],
    point: DVec3,
    strip: f64,
) -> Result<(DVec3, DVec3), String> {
    let near: Vec<&Touch> = (contacts.iter())
        .filter(|t| (t.point - point).length() < NEAR)
        .collect();
    let no_strip = || "they do not touch along a strip there to hinge about".to_owned();
    if near.len() < 2 {
        return Err(no_strip());
    }
    let n = near.len() as f64;
    let mean = near.iter().map(|t| t.point).sum::<DVec3>() / n;
    let normal = near
        .iter()
        .map(|t| t.normal)
        .sum::<DVec3>()
        .normalize_or_zero();
    let spread = |v: DVec3| {
        near.iter()
            .map(|t| {
                let d = t.point - mean;
                d * d.dot(v)
            })
            .sum::<DVec3>()
    };
    let start = near
        .iter()
        .map(|t| t.point - mean)
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .unwrap_or(DVec3::ZERO);
    if start.length() < 1e-9 {
        return Err(no_strip());
    }
    let mut axis = start.normalize();
    for _ in 0..64 {
        let next = spread(axis).normalize_or_zero();
        if next == DVec3::ZERO {
            break;
        }
        axis = next;
    }
    // Along the axis and across it, as root-mean-square spreads: a strip's length and width.
    let along = (near
        .iter()
        .map(|t| {
            let d = (t.point - mean).dot(axis);
            d * d
        })
        .sum::<f64>()
        / n)
        .sqrt();
    let across = (near
        .iter()
        .map(|t| ((t.point - mean) - axis * (t.point - mean).dot(axis)).length_squared())
        .sum::<f64>()
        / n)
        .sqrt();
    if along < across * strip {
        return Err("they touch over an area, not along a strip: no line to hinge about".into());
    }
    let reference = (normal - axis * normal.dot(axis)).normalize_or_zero();
    let reference = if reference == DVec3::ZERO {
        axis.any_orthonormal_vector()
    } else {
        reference
    };
    Ok((axis, reference))
}

/// Sweep steps each side of rest in which the first meeting of the two bodies is searched for (a
/// search resolution: the range itself comes from the geometry, see [`swing_range`]).
const SWEEP: u32 = 360;
/// Halvings that narrow the step where the bodies first meet.
const REFINE: u32 = 40;
/// How far two polygons may overlap, in m, and still count as apart (touching faces).
const TOUCH: f64 = 1e-9;

/// The swing range (rad, low ≤ 0 ≤ high, as the joint measures its angle) of the hinge about
/// `axis` through `at`: the angles either side of rest at which the two bodies' cross-sections
/// across the axis first meet. A cross-section is the hull of a body's nodes projected on the
/// plane across the axis; in that plane (x along `reference`, y along `axis × reference`) the turn
/// of B is a rotation of its hull.
pub(in crate::world) fn swing_range(
    a: &[DVec3],
    b: &[DVec3],
    at: DVec3,
    axis: DVec3,
    reference: DVec3,
) -> (f64, f64) {
    let across = axis.cross(reference);
    let flat = |nodes: &[DVec3]| {
        let pts = nodes
            .iter()
            .map(|p| {
                let d = *p - at;
                DVec2::new(d.dot(reference), d.dot(across))
            })
            .collect();
        convex_hull(pts)
    };
    let (fixed, moving) = (flat(a), flat(b));
    (
        -meeting(&fixed, &moving, -1.0),
        meeting(&fixed, &moving, 1.0),
    )
}

/// The first turn (rad, from rest, in `sign`'s direction) at which `moving` turned meets `fixed`
/// (`PI` if it never does): swept in `SWEEP` steps, then the step narrowed by bisection.
fn meeting(fixed: &[DVec2], moving: &[DVec2], sign: f64) -> f64 {
    let meets = |t: f64| {
        let (s, c) = (
            creeer_math::det::sin(sign * t),
            creeer_math::det::cos(sign * t),
        );
        let turned: Vec<DVec2> = moving
            .iter()
            .map(|p| DVec2::new(p.x * c - p.y * s, p.x * s + p.y * c))
            .collect();
        !separated(fixed, &turned)
    };
    let step = PI / f64::from(SWEEP);
    let mut free = 0.0;
    for k in 1..=SWEEP {
        let t = step * f64::from(k);
        if meets(t) {
            let (mut lo, mut hi) = (free, t);
            for _ in 0..REFINE {
                let mid = 0.5 * (lo + hi);
                if meets(mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return lo;
        }
        free = t;
    }
    PI
}

/// Whether two convex polygons (counter-clockwise hulls) are apart: some edge of one has the
/// other wholly beyond its line, to within `TOUCH`.
fn separated(p: &[DVec2], q: &[DVec2]) -> bool {
    let beyond = |poly: &[DVec2], other: &[DVec2]| {
        (0..poly.len()).any(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            // Outward normal of a counter-clockwise edge.
            let n = DVec2::new(b.y - a.y, a.x - b.x).normalize_or_zero();
            other.iter().all(|x| n.dot(*x - a) >= -TOUCH)
        })
    };
    beyond(p, q) || beyond(q, p)
}

/// The convex hull of `pts`, counter-clockwise (monotone chain).
fn convex_hull(mut pts: Vec<DVec2>) -> Vec<DVec2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let turns_left = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o) > 0.0;
    let mut hull: Vec<DVec2> = Vec::with_capacity(pts.len() * 2);
    for &p in &pts {
        while hull.len() >= 2 && !turns_left(hull[hull.len() - 2], hull[hull.len() - 1], p) {
            hull.pop();
        }
        hull.push(p);
    }
    let lower = hull.len() + 1;
    for &p in pts.iter().rev().skip(1) {
        while hull.len() >= lower && !turns_left(hull[hull.len() - 2], hull[hull.len() - 1], p) {
            hull.pop();
        }
        hull.push(p);
    }
    hull.pop();
    hull
}
