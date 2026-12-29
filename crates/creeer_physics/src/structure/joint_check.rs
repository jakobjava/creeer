//! TEMP (feature `profile`, `CREEER_CHECK_HESSIAN=1`), as `hessian_check.rs`: the blocks a joint
//! solve takes at a structure's nodes, against differences of the true forces.

use super::coupling::Coupling;
use super::group::Member;
use super::hessian_check::{Owned, owned, view};
use crate::so3;
use creeer_math::glam::DVec3;

/// Checks the coupling's blocks at the nodes of structures that touch loose bodies
/// (`Coupling::structure_stiffness`), as [`check`] does the bodies' own: how far off they are, and
/// how far with the nodes' moves alone (`Coupling::node_stiffness`, the structure's own factor).
pub(super) fn check_joints(members: &[Member<'_>], coupling: &dyn Coupling, label: &str) {
    let structure = |m: usize| !members[m].0.elements.is_empty();
    let mut nodes: Vec<(usize, usize)> = (coupling.rigid_coupling().iter())
        .flat_map(|c| [c.0, c.1])
        .filter(|n| structure(n.0))
        .collect();
    nodes.sort_unstable();
    nodes.dedup();
    if nodes.is_empty() {
        return;
    }
    let base = owned(members);
    let blocks = coupling.structure_stiffness(&nodes);
    let e = 1e-7;
    let all = |o: &Owned| -> Vec<Vec<DVec3>> {
        let mut g: Vec<Vec<DVec3>> = (members.iter())
            .map(|(s, _)| vec![DVec3::ZERO; 2 * s.node_count()])
            .collect();
        coupling.add_gradient(&view(o), &mut g);
        g
    };
    for &(m, node) in &nodes {
        let n = members[m].0.node_count();
        let mut truth = [[0.0; 6]; 6];
        for k in 0..6 {
            let pushed = |e: f64| {
                let mut o = base.clone();
                let mut d = DVec3::ZERO;
                d[k % 3] = e;
                if k < 3 {
                    o[m].0[node] += d;
                } else {
                    o[m].1[node] = (so3::exp(d) * o[m].1[node]).normalize();
                }
                all(&o)
            };
            let (p, q) = (pushed(e), pushed(-e));
            for r in 0..6 {
                let b = node + (r / 3) * n;
                truth[r][k] = (p[m][b][r % 3] - q[m][b][r % 3]) / (2.0 * e);
            }
        }
        let mut used = [[0.0; 6]; 6];
        for b in blocks
            .iter()
            .filter(|b| b.0 == (m, node) && b.1 == (m, node))
        {
            for (x, a) in used.iter_mut().flatten().zip(b.2.iter().flatten()) {
                *x += a;
            }
        }
        let mut moves = [[0.0; 6]; 6];
        for (_, b) in coupling.node_stiffness(m).iter().filter(|b| b.0 == node) {
            for r in 0..3 {
                for c in 0..3 {
                    moves[r][c] += b.col(c)[r];
                }
            }
        }
        let size = |a: &[[f64; 6]; 6], b: &[[f64; 6]; 6], (r0, c0): (usize, usize)| {
            (0..3)
                .flat_map(|r| (0..3).map(move |c| (r0 + r, c0 + c)))
                .map(|(r, c)| (a[r][c] - b[r][c]).abs())
                .fold(0.0, f64::max)
        };
        let none = [[0.0; 6]; 6];
        let part = |at| {
            let scale = size(&truth, &none, at);
            (
                scale,
                size(&used, &truth, at) / scale,
                size(&moves, &truth, at) / scale,
            )
        };
        let ((t, tn, to), (_, cn, _), (r, rn, _)) = (part((0, 0)), part((0, 3)), part((3, 3)));
        eprintln!(
            "JOINT {label} member {m} node {node}: moves {t:.2e} N/m off by {tn:.1e} (moves alone {to:.1e}); cross off by {cn:.1e}; turns {r:.2e} N m off by {rn:.1e}"
        );
    }
}
