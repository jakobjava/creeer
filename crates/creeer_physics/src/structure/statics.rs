//! Static equilibrium of structures under gravity and loads.
//!
//! - [`linear`]: small deformations, one sparse solve K·u = f (exact FEM, ADR-0002).
//! - [`nonlinear`]: large deformations (buckling, big deflections), by minimising the
//!   potential energy with the same Newton/line-search machinery as dynamics. A backward
//!   Euler step with an enormous time step *is* that minimisation: the inertia terms
//!   (∝ 1/β²) vanish and only elastic energy and external work remain.

use super::Structure;
use super::element::MEASURES;
use super::solver::{ImplicitSolver, Refactoring, Scheme};
use crate::sparse::{Cholesky, NotPositiveDefinite};
use creeer_math::glam::{DMat3, DQuat, DVec3};

/// Small-deformation equilibrium: returns the displacement and the rotation vector of every
/// node, without changing the structure. A member's measures at rest are its initial strain
/// (`−plastic −thermal`), whose internal force belongs on the right-hand side:
/// `K·u = f_ext − Σ BᵀK·s_rest`, so a heated or plastically set member stands displaced
/// under no load, as it does dynamically.
///
/// # Errors
/// If the structure is a mechanism (it can move without deforming, e.g. not supported).
pub fn linear(s: &Structure) -> Result<(Vec<DVec3>, Vec<DVec3>), NotPositiveDefinite> {
    let n = s.node_count();
    let mut diag = vec![DMat3::ZERO; 2 * n];
    let mut off = vec![DMat3::ZERO; s.off_block_count()];
    s.assemble(false, 0.0, |_| 1.0, &mut diag, &mut off);
    let mut chol = Cholesky::new(s.symbolic());
    chol.factor(&diag, &off)?;
    let mut f: Vec<DVec3> = (0..n)
        .map(|i| {
            let field = s
                .planet
                .as_ref()
                .map_or(DVec3::ZERO, |g| g.acceleration(s.position[i]) * s.mass[i]);
            (s.gravity * s.mass[i] + s.load[i] + field) * s.free_translation[i]
        })
        .chain((0..n).map(|i| s.torque[i] * s.free_rotation[i]))
        .collect();
    // The initial-strain force at rest: each element's elastic measures there
    // (`kinematics` at the rest shape already reads `−plastic −thermal`), through its
    // stiffness and gradients, masked to the free axes as the external loads are.
    let mut init = vec![DVec3::ZERO; 2 * n];
    for e in &s.elements {
        let (rest_s, g) = e.kinematics(s.rest[e.a], DMat3::IDENTITY, s.rest[e.b], DMat3::IDENTITY);
        let force = e.stiffness.apply(&rest_s);
        for group in 0..4 {
            let mut v = DVec3::ZERO;
            for m in 0..MEASURES {
                v += g[m][group] * force[m];
            }
            init[s.block(e.a, e.b, group)] += v;
        }
    }
    for i in 0..2 * n {
        f[i] -= init[i] * s.block_mask(i);
    }
    chol.solve(&mut f);
    let rotations = f.split_off(n);
    Ok((f, rotations))
}

/// Large-deformation equilibrium: moves the structure to the configuration of minimum
/// potential energy (starting from its current one) and zeroes its velocities. Returns the
/// Newton iterations used.
///
/// Members the load compresses enough are split (`buckling.rs`), and the structure with its
/// new joints is solved again until none is: in equilibrium only as it was before the split,
/// a 120 m tower rang at its new joints for seconds when its motion began (F5).
///
/// The structure must be supported: a free body under load has no equilibrium.
pub fn nonlinear(s: &mut Structure, max_iterations: u32) -> u32 {
    let mut iterations = 0;
    loop {
        let elements = s.element_count();
        iterations += equilibrium(s, max_iterations);
        if s.element_count() == elements {
            return iterations;
        }
    }
}

/// Settles a member just made into its sag: moves it to the equilibrium of its weight and loads
/// on nodes `held` (where it rests), its velocities kept. A member made from a rigid item starts
/// in it rather than straight, where it would fall into it and ring (G2.11, ADR-0005).
///
/// It rests on its supports as a board lies across two sills: the one nearest its middle a pin,
/// the others rollers that let it slide along them. (All pinned, its sag would stretch it
/// between them as a cable: a 4 m board 4 % stiffer. A board's ends slide on their sills, its
/// sag's pull being far beyond what friction holds.) The equilibrium is found in a frame
/// turned so that its weight acts along −y, where a roller is a mask, and turned back.
///
/// Returns how far a node moved most (m); `None`, the structure as it was, if fewer than two
/// nodes are held, it is held fast already, the solve did not converge, or a node would move
/// further than `most` (m: held too little to stand as it lies).
pub fn settle(s: &mut Structure, held: &[super::NodeId], most: f64) -> Option<f64> {
    let mut nodes = held.to_vec();
    nodes.sort_unstable();
    nodes.dedup();
    if nodes.len() < 2 || s.is_anchored() {
        return None;
    }
    #[allow(clippy::cast_precision_loss)] // a member's few nodes
    let centre = s.position.iter().sum::<DVec3>() / s.node_count() as f64;
    let field = (s.planet.as_ref()).map_or(DVec3::ZERO, |p| p.acceleration(centre));
    let weight = s.gravity + field;
    if weight.length() <= 0.0 {
        return None;
    }
    let turn = DQuat::from_rotation_arc(-weight.normalize(), DVec3::Y);
    let saved = s.clone();
    for p in &mut s.position {
        *p = turn * (*p - centre);
    }
    for q in &mut s.orientation {
        *q = turn * *q;
    }
    for f in s.load.iter_mut().chain(&mut s.torque) {
        *f = turn * *f;
    }
    (s.gravity, s.planet) = (DVec3::NEG_Y * weight.length(), None);
    let pin = (nodes.iter().copied())
        .min_by(|a, b| s.position[*a].length().total_cmp(&s.position[*b].length()))
        .expect("two held");
    for &n in &nodes {
        s.free_translation[n] = if n == pin {
            DVec3::ZERO
        } else {
            DVec3::X + DVec3::Z
        };
    }
    for (v, w) in s.velocity.iter_mut().zip(&mut s.angular_velocity) {
        *v = DVec3::ZERO;
        *w = DVec3::ZERO;
    }
    let mut solver = ImplicitSolver::new(s, Scheme::BackwardEuler, 1.0e3, 1);
    solver.max_iterations = 100;
    solver.refactoring = Refactoring::EveryIteration;
    solver.tolerance = 1.0e-10;
    solver.step(s);
    let back = turn.conjugate();
    for p in &mut s.position {
        *p = centre + back * *p;
    }
    for q in &mut s.orientation {
        *q = (back * *q).normalize();
    }
    let moved = (s.position.iter().zip(&saved.position))
        .map(|(a, b)| (*a - *b).length())
        .fold(0.0, f64::max);
    if solver.unconverged || s.node_count() != saved.node_count() || moved.is_nan() || moved > most
    {
        *s = saved;
        return None;
    }
    (s.gravity, s.planet) = (saved.gravity, saved.planet);
    s.load = saved.load;
    s.torque = saved.torque;
    s.free_translation = saved.free_translation;
    s.velocity = saved.velocity;
    s.angular_velocity = saved.angular_velocity;
    Some(moved)
}

/// One solve of [`nonlinear`].
fn equilibrium(s: &mut Structure, max_iterations: u32) -> u32 {
    // β = 1000 s: inertia terms are ~10⁻⁶ of a typical stiffness and play no role in the
    // equilibrium; a larger β only worsens the matrix condition (10⁶× at 10⁶ s).
    let mut solver = ImplicitSolver::new(s, Scheme::BackwardEuler, 1.0e3, 1);
    solver.max_iterations = max_iterations;
    solver.refactoring = Refactoring::EveryIteration;
    solver.tolerance = 1.0e-10;
    solver.step(s);
    for (v, w) in s.velocity.iter_mut().zip(&mut s.angular_velocity) {
        *v = DVec3::ZERO;
        *w = DVec3::ZERO;
    }
    solver.last_iterations
}
