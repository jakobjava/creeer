//! Deterministic f64 TGS (Temporal Gauss-Seidel) + split-impulse solver for rigid-body groups
//! (loose parts, piles, characters, ragdolls, grips, struts).

mod body;
mod contact;
#[cfg(test)]
mod contact_tests;
mod joint_pos;
mod joints;
mod manifold;
mod struts;

use super::Body;
use super::contact::Contacts;
use body::{TgsBody, point_inv_mass_mat, skew};
use creeer_math::glam::{DQuat, DVec3};
use std::collections::HashMap;

/// Persistent cross-tick warm-start key: `(global_a, global_b_or_max, quantized_local_a, which)`:
/// `which` of the faces that meet at that place (`manifold.rs`).
pub(in crate::world) type WarmKey = (usize, usize, [i32; 3], u32);
/// Persistent cross-tick warm-start entry: `(normal_force, tangent_force_world, normal_world)`.
pub(in crate::world) type WarmEntry = (f64, DVec3, DVec3);
/// Persistent cross-tick warm-start contact cache.
pub(in crate::world) type WarmMap = HashMap<WarmKey, WarmEntry>;

/// Substeps per 60 Hz step (4.17 ms each): handles fast spins, ragdolls, and stacks cleanly.
const SUBSTEPS: usize = 4;
/// Gauss-Seidel velocity iterations per substep.
const VEL_ITERS: usize = 24;
/// Direct position-projection sweeps per substep (split-impulse: adds zero velocity).
const POS_ITERS: usize = 6;
/// Extra fast joint-only position sweeps per substep to keep multi-link chains tight (< 1 µm).
const JOINT_POS_ITERS: usize = 16;
/// Contact restitution speed threshold (m/s): resting & settling bodies never micro-bounce.
const RESTITUTION_THRESHOLD: f64 = 0.25;
/// Penetration allowance before position projection (m): prevents resting multi-contact jitter.
const POS_SLOP: f64 = 5e-5;
/// Fraction of remaining penetration removed per position sweep.
const POS_FACTOR: f64 = 0.7;
/// Max positional shift per contact per sweep (m) for smooth depenetration of deep overlaps.
const MAX_POS_CORR: f64 = 0.05;
/// Velocity correction (m/s, rad/s) under which the velocity sweeps stop early:
/// warm-started groups settle in a few sweeps instead of the full budget (a
/// 156-body bonded crown ran all 64 iterations in all 4 substeps, 27 ms/tick
/// measured; the residual after stopping is below sleep thresholds).
const VEL_EPS: f64 = 1e-5;
/// Position correction (m, rad) under which the projection sweeps stop early
/// (residual penetration then stays ≪ 1 µm).
const POS_EPS: f64 = 1e-7;

/// Whether a projection sweep moved any body by less than [`POS_EPS`]
/// (translation in metres, rotation in radians: twice the vector part of the
/// relative quaternion).
fn pos_converged(tb: &[TgsBody], prev_pos: &[DVec3], prev_rot: &[DQuat]) -> bool {
    tb.iter().enumerate().all(|(i, b)| {
        (b.pos - prev_pos[i]).length() < POS_EPS
            && (b.rot * prev_rot[i].conjugate()).xyz().length() * 2.0 < POS_EPS
    })
}

fn commit_bodies(bodies: &mut [&mut Body], tb: &[TgsBody]) {
    for (body, b) in bodies.iter_mut().zip(tb) {
        let s = &mut body.structure;
        s.position[0] = b.pos;
        s.orientation[0] = b.rot;
        s.velocity[0] = b.vel;
        s.angular_velocity[0] = b.ang;
        body.solver.reset_history(&body.structure);
        body.solver.unconverged = false;
        body.solver.still_owed = false;
        body.crushing = false;
    }
}

/// Steps a pure rigid-body group by `dt` using substepped TGS + split-impulse projection.
pub(super) fn step(
    bodies: &mut [&mut Body],
    contacts: &mut Contacts,
    dt: f64,
    group: &[usize],
    warm_in: &WarmMap,
    warm_out: &mut Vec<(WarmKey, WarmEntry)>,
) {
    let mut tb: Vec<TgsBody> = bodies.iter().map(|b| TgsBody::from_body(b)).collect();
    // Share momentum with the added water once, before any substep; from here the
    // effective mass (dry + added) carries forces and impulses.
    for b in &mut tb {
        b.exchange_momentum();
    }
    #[allow(clippy::cast_precision_loss)] // constant 4
    let h = dt / SUBSTEPS as f64;
    let mut cm = manifold::build(&tb, contacts, group, warm_in, h);
    let mut jts = joints::build_joints(&contacts.joints.list, h);
    let mut struts = struts::build_struts(&tb, &contacts.joints.struts);
    let mut grips = struts::build_grips(&contacts.joints.grips);

    // Fast exact 2nd-order Verlet path for unconstrained free bodies (orbits, falling balls).
    if cm.is_empty() && jts.is_empty() && struts.is_empty() && grips.is_empty() {
        for _ in 0..SUBSTEPS {
            for b in &mut tb {
                b.step_free(h);
            }
        }
        commit_bodies(bodies, &tb);
        return;
    }

    // Exact 2nd-order symplectic RATTLE path for pure jointed mechanisms (pendulums, chains).
    if cm.is_empty()
        && struts.is_empty()
        && grips.is_empty()
        && !jts.is_empty()
        && joints::rattle_eligible(&jts)
    {
        let j_sub = SUBSTEPS * 2;
        #[allow(clippy::cast_precision_loss)]
        let hj = dt / j_sub as f64;
        let mut jts = joints::build_joints(&contacts.joints.list, hj);
        for _ in 0..j_sub {
            for b in &mut tb {
                b.update_inertia();
                b.integrate_forces(0.5 * hj);
            }
            for j in &mut jts {
                j.prepare_substep(&mut tb, hj);
            }
            for iter in 0..VEL_ITERS {
                if jts.len() >= 2 && (iter % 4 == 3 || iter + 1 == VEL_ITERS) {
                    joint_pos::solve_points_block(&mut jts, &mut tb, hj, true);
                }
                for j in &mut jts {
                    j.solve_vel(&mut tb, hj);
                }
            }
            for j in &mut jts {
                j.accumulate_totals();
            }
            for b in &mut tb {
                b.integrate_pose(hj);
            }
            for _ in 0..JOINT_POS_ITERS {
                for j in &jts {
                    j.solve_pos(&mut tb);
                }
                for b in &mut tb {
                    b.update_inertia();
                }
            }
            for b in &mut tb {
                b.integrate_forces(0.5 * hj);
            }
            if jts.len() >= 2 {
                for _ in 0..2 {
                    joint_pos::solve_points_block(&mut jts, &mut tb, 0.0, false);
                    for j in &mut jts {
                        j.project_point_vel(&mut tb);
                    }
                }
            } else {
                jts[0].project_point_vel(&mut tb);
            }
        }
        commit_bodies(bodies, &tb);
        joints::write_back(&jts, &mut contacts.joints.list, dt);
        return;
    }

    let vel_iters = VEL_ITERS.max(tb.len() * 2).min(64);
    let pos_iters = POS_ITERS.max(tb.len() / 2).min(16);
    // Snapshots for the sweeps' convergence early-outs (reused every substep).
    let mut prev_vel = vec![DVec3::ZERO; tb.len()];
    let mut prev_ang = vec![DVec3::ZERO; tb.len()];
    let mut prev_pos = vec![DVec3::ZERO; tb.len()];
    let mut prev_rot = vec![DQuat::IDENTITY; tb.len()];
    for sub in 0..SUBSTEPS {
        let last_sub = sub + 1 == SUBSTEPS;
        for b in &mut tb {
            b.update_inertia();
            b.integrate_forces(h);
        }
        for i in 0..cm.len() {
            cm.prepare_substep(i, &tb, h, last_sub);
        }
        for i in 0..cm.len() {
            cm.apply_warm_start(i, &mut tb);
        }
        for j in &mut jts {
            j.prepare_substep(&mut tb, h);
        }
        for s in &mut struts {
            s.prepare_substep(&tb, h);
        }
        for s in &struts {
            s.apply_warm_start(&mut tb);
        }
        for g in &mut grips {
            g.prepare_substep(sub, SUBSTEPS, h);
        }
        for iter in 0..vel_iters {
            // The convergence snapshots are read only from the fourth sweep on, so the
            // copies before it are dead work; taking them exactly when the check can
            // run keeps every value identical (exact redundancy, no skipped solve).
            if iter >= 4 {
                for (i, b) in tb.iter().enumerate() {
                    prev_vel[i] = b.vel;
                    prev_ang[i] = b.ang;
                }
            }
            for s in &mut struts {
                s.solve_vel(&mut tb, h);
            }
            for g in &mut grips {
                g.solve_vel(&mut tb, h);
            }
            for (n, f) in cm.normal.iter_mut().zip(&mut cm.friction) {
                // The methods' own no-op guards (kn <= 0, friction <= 0 or jn <= 0) are
                // hoisted: the skipped calls return before touching anything, so the
                // skip is exact and order-preserving.
                if n.kn > 0.0 {
                    n.solve_normal(&mut tb, f);
                }
            }
            for (i, (n, f)) in cm.normal.iter_mut().zip(&mut cm.friction).enumerate() {
                if (n.flags & contact::FLAG_HAS_FRICTION) != 0 && n.jn > 0.0 {
                    contact::solve_friction(n, f, &mut cm.cold, i, &mut tb, h);
                }
            }
            if jts.len() >= 2 && (iter % 4 == 0 || iter + 1 == vel_iters) {
                joint_pos::solve_points_block(&mut jts, &mut tb, h, true);
            }
            for j in &mut jts {
                j.solve_vel(&mut tb, h);
            }
            // Converged: the sweep moved nothing by more than the residual
            // tolerance (after at least one block solve, so chains are tight).
            if iter >= 4 {
                let mut delta = 0.0f64;
                for (i, b) in tb.iter().enumerate() {
                    delta = delta
                        .max((b.vel - prev_vel[i]).length())
                        .max((b.ang - prev_ang[i]).length());
                }
                if delta < VEL_EPS {
                    break;
                }
            }
        }
        // One final normal-only pass so tilted-surface friction never leaves `vn < 0`.
        for (n, f) in cm.normal.iter_mut().zip(&mut cm.friction) {
            if n.kn > 0.0 {
                n.solve_normal(&mut tb, f);
            }
        }
        // That pass may have lowered `jn` under friction solved against the old one:
        // clamp friction to the new cap, then solve the joints once more, so the
        // substep's velocity solve ends consistent in contacts and joints alike
        // (not normal-last, joints-broken).
        for (n, f) in cm.normal.iter_mut().zip(&mut cm.friction) {
            if (n.flags & contact::FLAG_HAS_FRICTION) != 0 {
                contact::clamp_friction(n, f, &mut tb);
            }
        }
        for j in &mut jts {
            j.solve_vel(&mut tb, h);
        }
        // Tiny micro-jitter settle for bodies already nearly still on frictional contact
        // (never touches rolling spheres, frictionless ice, carried grips, or moving bodies).
        if !cm.is_empty() && grips.is_empty() {
            let mut active = vec![false; tb.len()];
            let mut any_fric = false;
            for (n, c) in cm.normal.iter().zip(&cm.cold) {
                if n.jn > 0.0
                    && (n.flags & contact::FLAG_HAS_FRICTION) != 0
                    && c.radius_a == 0.0
                    && c.radius_b == 0.0
                {
                    active[n.a as usize] = true;
                    any_fric = true;
                    if let Some(b) = n.body_b() {
                        active[b] = true;
                    }
                }
            }
            let is_ragdoll = !jts.is_empty() && tb.len() >= 2;
            let can_snap = is_ragdoll || (jts.is_empty() && struts.is_empty());
            let (v_snap, w_snap) = if is_ragdoll {
                (0.005, 0.03)
            } else {
                (0.0012, 0.008)
            };
            if can_snap
                && any_fric
                && tb.iter().all(|b| {
                    b.vel.length_squared() < v_snap * v_snap
                        && b.ang.length_squared() < w_snap * w_snap
                })
            {
                for b in &mut tb {
                    b.vel = DVec3::ZERO;
                    b.ang = DVec3::ZERO;
                }
            } else if struts.is_empty() && (jts.is_empty() || is_ragdoll) {
                let damp = if any_fric && is_ragdoll {
                    active.fill(true);
                    0.5
                } else {
                    0.85
                };
                for (i, b) in tb.iter_mut().enumerate() {
                    if active[i]
                        && b.vel.length_squared() < 0.005 * 0.005
                        && b.ang.length_squared() < 0.08 * 0.08
                    {
                        b.vel *= damp;
                        b.ang *= damp;
                    }
                }
            }
        }
        for (n, c) in cm.normal.iter().zip(&mut cm.cold) {
            c.jn_total += n.jn;
        }
        for j in &mut jts {
            j.accumulate_totals();
        }
        for b in &mut tb {
            b.integrate_pose(h);
        }
        for _ in 0..pos_iters {
            for (i, b) in tb.iter().enumerate() {
                prev_pos[i] = b.pos;
                prev_rot[i] = b.rot;
            }
            for j in &jts {
                j.solve_pos(&mut tb);
            }
            for (n, c) in cm.normal.iter().zip(&cm.cold) {
                contact::TgsContacts::solve_pos(n, c, &mut tb);
            }
            for b in &mut tb {
                b.update_inertia();
            }
            if pos_converged(&tb, &prev_pos, &prev_rot) {
                break;
            }
        }
        if !jts.is_empty() {
            for _ in 0..JOINT_POS_ITERS {
                for (i, b) in tb.iter().enumerate() {
                    prev_pos[i] = b.pos;
                    prev_rot[i] = b.rot;
                }
                for j in &jts {
                    j.solve_pos(&mut tb);
                }
                for b in &mut tb {
                    b.update_inertia();
                }
                if pos_converged(&tb, &prev_pos, &prev_rot) {
                    break;
                }
            }
            // Pose integration and position projection moved the joint points without
            // touching velocities: project the point velocities onto the new joint
            // configuration, as the pure-joint RATTLE path does, or every contacting
            // limb ends the substep with its pivot point moving.
            if jts.len() >= 2 {
                for _ in 0..2 {
                    joint_pos::solve_points_block(&mut jts, &mut tb, 0.0, false);
                    for j in &mut jts {
                        j.project_point_vel(&mut tb);
                    }
                }
            } else {
                jts[0].project_point_vel(&mut tb);
            }
        }
    }

    commit_bodies(bodies, &tb);
    // Friction heat of the sliding contacts, in world body indices.
    for (n, f) in cm.normal.iter().zip(&cm.friction) {
        if f.friction_work_j > 0.0 {
            contacts.friction_j.push((
                group[n.a as usize],
                n.body_b().map(|b| group[b]),
                f.friction_work_j,
            ));
        }
    }
    manifold::write_back(&cm, contacts, dt, h, group, warm_out);
    joints::write_back(&jts, &mut contacts.joints.list, dt);
}
