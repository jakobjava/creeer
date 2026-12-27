//! What a round of the group's minimisation starts from (`minimise.rs`): the forces left over, the
//! rigid bodies' matrices, and the direction.

use super::blocks::Block;
use super::coupled::Coupled;
use super::group::{Coupling, Member, states};
use super::lbfgs::Lbfgs;
use super::line_search::downhill;
use super::rigid_system::RigidSystem;
use creeer_math::glam::DVec3;

/// Whether the joint solve has every loose body.
pub(super) fn takes_all(coupled: &Option<Coupled>, rigid: &[Option<Block>]) -> bool {
    (coupled.as_ref())
        .is_some_and(|c| (rigid.iter().enumerate()).all(|(m, r)| r.is_none() || c.contains(m)))
}

/// The objective where the members are, each one's part of it kept and its forces gathered.
pub(super) fn evaluated(members: &mut [Member<'_>], coupling: &dyn Coupling) -> f64 {
    let mut objective = coupling.energy(&states(members));
    for (s, v) in members.iter_mut() {
        (v.work.current_own, v.work.current_elastic) = v.work.evaluate(s, false, true);
        objective += v.work.current_own;
        v.work.gather(s);
    }
    objective
}

/// The member's residual (−β²·∇G, fixed axes zeroed) including the coupling's forces.
pub(super) fn residuals(
    members: &mut [Member<'_>],
    coupling: &dyn Coupling,
    gradient: &mut [Vec<DVec3>],
) {
    for g in gradient.iter_mut() {
        g.fill(DVec3::ZERO);
    }
    coupling.add_gradient(&states(members), gradient);
    for ((s, v), g) in members.iter_mut().zip(gradient.iter()) {
        let scale = v.work.beta * v.work.beta;
        for (block, (d, g)) in v.work.direction.iter_mut().zip(g).enumerate() {
            *d -= *g * s.block_mask(block) * scale;
        }
    }
}

/// The rigid bodies' matrices made again with the coupling's stiffness, and their joint system
/// (`old` its last).
pub(super) fn remake(
    old: Option<RigidSystem>,
    members: &[Member<'_>],
    coupling: &dyn Coupling,
    rigid: &mut [Option<[[f64; 6]; 6]>],
) -> Option<RigidSystem> {
    for (m, slot) in rigid.iter_mut().enumerate() {
        *slot = members[m]
            .1
            .rigid_matrix(members[m].0, coupling.rigid_stiffness(m));
    }
    RigidSystem::again(old, members, coupling, rigid)
}

/// Each member's own positive-definite preconditioned direction (fallback when a coupled
/// or L-BFGS direction goes uphill or fails line search).
pub(super) fn spd_direction(
    members: &mut [Member<'_>],
    rigid: &[Option<[[f64; 6]; 6]>],
    residual: &[DVec3],
    offsets: &[usize],
    direction: &mut [DVec3],
) {
    direction.copy_from_slice(residual);
    for (m, ((s, v), matrix)) in members.iter_mut().zip(rigid).enumerate() {
        let range = offsets[m]..offsets[m] + v.work.direction.len();
        v.precondition(s, &mut direction[range], matrix.as_ref());
    }
}

/// The direction down from `residual`: by L-BFGS on the group's matrices (each member's own, the
/// loose bodies' together, the joint solve). False where they all point uphill, which the line
/// search would take for the minimum, freezing the group: it is each member's own then.
pub(super) fn descend(
    members: &mut [Member<'_>],
    coupling: &dyn Coupling,
    rigid: &[Option<Block>],
    (system, coupled): (&mut Option<RigidSystem>, &mut Option<Coupled>),
    lbfgs: &mut Lbfgs,
    (residual, offsets): (&[DVec3], &[usize]),
    direction: &mut [DVec3],
) -> bool {
    for again in [false, true] {
        // The joint matrix knows how the pushes turn with the bodies, and where that outweighs the
        // rest its direction goes up. Then it does without. (Each structure left to its own matrix instead,
        // two nailed poles, let go, were not solved in 500 rounds, ADR-0135.)
        if again {
            lbfgs.clear();
            if !(coupled.as_mut()).is_some_and(|c| c.unbent(members, coupling, rigid)) {
                break;
            }
        }
        direction.copy_from_slice(residual);
        lbfgs.direction(direction, |all| {
            let kept = coupled.as_ref().map(|c| c.residuals(all, offsets));
            for (m, ((s, v), matrix)) in members.iter_mut().zip(rigid).enumerate() {
                if system.as_ref().is_some_and(|j| j.contains(m))
                    || coupled.as_ref().is_some_and(|c| c.contains(m))
                {
                    continue;
                }
                let range = offsets[m]..offsets[m] + v.work.direction.len();
                v.precondition(s, &mut all[range], matrix.as_ref());
            }
            if let Some(joint) = system.as_mut() {
                joint.solve(all, offsets);
            }
            if let (Some(c), Some(kept)) = (coupled.as_ref(), kept.as_ref()) {
                c.solve(members, all, kept, offsets);
            }
        });
        if downhill(residual, direction) > 0.0 {
            return true;
        }
    }
    spd_direction(members, rigid, residual, offsets, direction);
    false
}
