//! What the contacts' forces add to the step's matrix as the bodies turn under them: the second
//! derivative of each gap and slip times the force there.
//!
//! The Gauss-Newton blocks (`matrix.rs`) hold each contact's stiffness, not its force. A force F at
//! an arm r turns a body by F·r more or less as it turns: nothing beside a heavy body's inertia,
//! but 5 N at 10 cm outweigh what keeps a 100 g knife from turning within a step (0.2 N·m/rad),
//! and the light things on a struck bench took three rounds where one does (ADR-0135).
//! Unlike the stiffness it may push as well as hold: it is kept apart from the bodies' own
//! blocks, which must stay positive definite for the search to fall back on.

use super::turning::Turning;
use super::{Contacts, Measure, matrix::node, point};
use crate::so3::skew;
use crate::structure::group::{MemberState, NodeCoupling};
use creeer_math::glam::{DMat3, DVec3};

/// ½(u·vᵀ + v·uᵀ) − (u·v)·I: θᵀ of it θ is v·(θ×(θ×u)).
fn turned_twice(u: DVec3, v: DVec3) -> DMat3 {
    let outer = |u: DVec3, v: DVec3| DMat3::from_cols(u * v.x, u * v.y, u * v.z);
    (outer(u, v) + outer(v, u)) * 0.5 - DMat3::from_diagonal(DVec3::splat(u.dot(v)))
}

/// Adds `part` · `scale` at (3·`row`, 3·`column`) of `m6`.
fn put(m6: &mut [[f64; 6]; 6], (row, column): (usize, usize), part: DMat3, scale: f64) {
    for r in 0..3 {
        for c in 0..3 {
            m6[3 * row + r][3 * column + c] += part.col(c)[r] * scale;
        }
    }
}

impl Contacts {
    /// The blocks of every contact's force at `states`: each pair of nodes' (A's own, A with B,
    /// B's own).
    pub(super) fn bent(&self, states: &[MemberState<'_>]) -> Vec<NodeCoupling> {
        let geometry = self.geometry(states);
        let (at, measured, gaps) = (&geometry.at, &geometry.measured, geometry.gaps());
        let (_, forces, _) = self.normal_forces(&gaps, measured, false);
        let (_, dashpots, _) = self.dashpots(&gaps, measured);
        let mut out: Vec<NodeCoupling> = Vec::new();
        for (i, (c, &(_, _, n, slip, ra, rb))) in self.list.iter().zip(at.iter()).enumerate() {
            let flat = self.measures.get(i).is_none_or(|m| *m == Measure::Frozen);
            let push = if flat { dashpots[i] - forces[i] } else { 0.0 };
            let rub = if self.carried(i).is_none() {
                slip * (c.friction * c.lambda * self.smooth(slip.length()).1)
            } else {
                DVec3::ZERO
            };
            if push == 0.0 && rub == DVec3::ZERO {
                continue;
            }
            let (a, b) = (node(c.a), node(c.b));
            let mut own_a = [[0.0; 6]; 6];
            let mut own_b = [[0.0; 6]; 6];
            let mut cross = [[0.0; 6]; 6];
            put(&mut own_a, (1, 1), turned_twice(ra, n), push);
            put(&mut own_b, (1, 1), turned_twice(rb, n), -push);
            put(&mut own_a, (1, 1), turned_twice(ra, rub), 1.0);
            let anchor = point(c.anchor, states).1;
            put(&mut own_b, (1, 1), turned_twice(anchor, rub), -1.0);
            // The normal turning with one of them.
            if let Turning::Body { at, .. } = c.turning {
                let w = point(c.a, states).0 - point(c.b, states).0;
                let outer = |u: DVec3, v: DVec3| DMat3::from_cols(u * v.x, u * v.y, u * v.z);
                let level = |r: DVec3| DMat3::from_diagonal(DVec3::splat(n.dot(r)));
                let turn = skew(n);
                if Some(at) == a {
                    put(&mut own_a, (1, 1), turned_twice(n, w), push);
                    put(&mut own_a, (1, 1), turned_twice(n, ra), -2.0 * push);
                    put(&mut own_a, (1, 0), turn, push);
                    put(&mut own_a, (0, 1), turn, -push);
                    put(&mut cross, (1, 0), turn, -push);
                    put(&mut cross, (1, 1), level(rb) - outer(rb, n), -push);
                } else if Some(at) == b {
                    put(&mut own_b, (1, 1), turned_twice(n, w), push);
                    put(&mut own_b, (1, 1), turned_twice(n, rb), 2.0 * push);
                    put(&mut own_b, (1, 0), turn, -push);
                    put(&mut own_b, (0, 1), turn, push);
                    put(&mut cross, (0, 1), turn, -push);
                    put(&mut cross, (1, 1), level(ra) - outer(n, ra), push);
                }
            }
            let mut add =
                |a: Option<(usize, usize)>, b: Option<(usize, usize)>, m6: [[f64; 6]; 6]| {
                    let (Some(a), Some(b)) = (a, b) else { return };
                    match out.iter_mut().find(|c| (c.0, c.1) == (a, b)) {
                        Some(c) => {
                            for (x, y) in c.2.iter_mut().flatten().zip(m6.iter().flatten()) {
                                *x += y;
                            }
                        }
                        None => out.push((a, b, m6)),
                    }
                };
            add(a, a, own_a);
            add(b, b, own_b);
            add(a, b, cross);
        }
        out
    }
}
