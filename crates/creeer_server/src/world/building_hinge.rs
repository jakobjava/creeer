//! A hinge (G3, ADR-0070 task 2): two parts that touch along a strip stay two bodies, joined by
//! a physics hinge whose axis is that strip's line, found from the contact between them (no axis
//! is written down anywhere). Its range is what the contact allows (ruling 1): the parts' own
//! faces stop it, so the joint lets the two collide.

use super::*;
use crate::world::building::{NEAR, TOUCHING};
use creeer_building::fasteners::{Fastener, Kind};
use creeer_physics::structure::{ImplicitSolver, Scheme};
use creeer_physics::world::Touch;
use creeer_physics::world::joint::{Joint, Kind as JointKind};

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
        let contacts: Vec<Touch> = (self.world.touching(xi, TOUCHING).into_iter())
            .filter(|t| t.other.is_some_and(|(j, _)| j == yi))
            .collect();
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
        let mut joint = Joint::new(
            &self.world,
            ((xi, nx), Some((yi, ny))),
            (point, axis, reference),
            JointKind::Hinge { range: None },
        );
        // Touching along the strip, the parts stop each other: their faces are the range.
        joint.collide = true;
        joint.friction = friction;
        joint.damping = damping;
        self.world.join(joint);
        Ok(())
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
