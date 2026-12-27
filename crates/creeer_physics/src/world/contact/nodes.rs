//! The contacts' whole stiffness at the nodes of structures that touch loose bodies: what the
//! joint solve of the two takes (`structure/coupled.rs`, ADR-0131).

use super::matrix::{add_block, add_outer, add_turns, node};
use super::{Contacts, Law, Side};
use crate::structure::group::NodeCoupling;
use creeer_math::glam::{DMat3, DVec3};

/// The block between nodes `a` and `b` of a member, made if it is not there.
fn at(out: &mut Vec<NodeCoupling>, a: (usize, usize), b: (usize, usize)) -> &mut [[f64; 6]; 6] {
    let i = match out.iter().rposition(|c| (c.0, c.1) == (a, b)) {
        Some(i) => i,
        None => {
            out.push((a, b, [[0.0; 6]; 6]));
            out.len() - 1
        }
    };
    &mut out[i].2
}

impl Contacts {
    /// Every contact's and joint's own block at each of `nodes` (of structures, sorted) it is on,
    /// translations and turns at its lever arm, as `rigid_blocks` gives them for a rigid body; a face's
    /// between all its corners, whichever of the structure's nodes they are on.
    pub(super) fn structure_blocks(&self, nodes: &[(usize, usize)]) -> Vec<NodeCoupling> {
        let mut out: Vec<NodeCoupling> = Vec::new();
        let structure = |side: Side| node(side).filter(|n| nodes.binary_search(n).is_ok());
        for (i, c) in self.list.iter().enumerate() {
            let (a, b) = (structure(c.a), structure(c.b));
            if a.is_none() && b.is_none() {
                continue;
            }
            for (arm_a, arm_b, h) in self.arms_and_blocks(i) {
                if h == DMat3::ZERO {
                    continue;
                }
                for (n, arm) in [(a, arm_a), (b, arm_b)] {
                    if let Some(n) = n {
                        add_block(at(&mut out, n, n), arm, arm, h, 1.0);
                    }
                }
            }
            if c.twist_stiffness > 0.0 {
                for n in [a, b].into_iter().flatten() {
                    add_turns(at(&mut out, n, n), c.normal, c.twist_stiffness);
                }
            }
            let Law::Patch { patch, vertex: 3 } = c.law else {
                continue;
            };
            let Some(stiffness) = &self.pairs[patch] else {
                continue;
            };
            let first = self.patches[patch].first;
            let corners = &self.list[first..first + 4];
            for on_a in [true, false] {
                let on = |k: usize| structure(if on_a { corners[k].a } else { corners[k].b });
                let levers = self.levers(first, on_a);
                for (k, row) in stiffness.iter().enumerate() {
                    for (l, &kl) in row.iter().enumerate() {
                        if let (Some(nk), Some(nl)) = (on(k), on(l))
                            && nk.0 == nl.0
                        {
                            add_outer(at(&mut out, nk, nl), levers[k], levers[l], kl);
                        }
                    }
                }
            }
        }
        for &(member, n, m6) in &self.joints.nodes {
            if nodes.binary_search(&(member, n)).is_err() {
                continue;
            }
            let into = at(&mut out, (member, n), (member, n));
            for (row, add) in into.iter_mut().zip(&m6) {
                row.iter_mut().zip(add).for_each(|(x, y)| *x += y);
            }
        }
        out
    }
}

/// Adds the gradient `g` at `arm` from a member's node.
pub(super) fn push(
    gradient: &mut [Vec<DVec3>],
    (member, node): (usize, usize),
    g: DVec3,
    arm: DVec3,
) {
    let half = gradient[member].len() / 2;
    gradient[member][node] += g;
    gradient[member][half + node] += arm.cross(g);
}
