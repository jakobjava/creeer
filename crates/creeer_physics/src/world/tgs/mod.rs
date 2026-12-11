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
use creeer_math::glam::DVec3;
use std::collections::HashMap;

/// Persistent cross-tick warm-start key: `(global_a, global_b_or_max, quantized_local_a)`.
pub(in crate::world) type WarmKey = (usize, usize, [i32; 3]);
/// Persistent cross-tick warm-start entry: `(normal_force, tangent_force_world)`.
pub(in crate::world) type WarmEntry = (f64, DVec3);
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
    if cm.is_empty() && struts.is_empty() && grips.is_empty() && !jts.is_empty() {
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
    for sub in 0..SUBSTEPS {
        let last_sub = sub + 1 == SUBSTEPS;
        for b in &mut tb {
            b.update_inertia();
            b.integrate_forces(h);
        }
        for c in &mut cm {
            c.prepare_substep(&tb, h, last_sub);
        }
        for c in &mut cm {
            c.apply_warm_start(&mut tb);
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
            for s in &mut struts {
                s.solve_vel(&mut tb, h);
            }
            for g in &mut grips {
                g.solve_vel(&mut tb, h);
            }
            for c in &mut cm {
                c.solve_normal(&mut tb);
            }
            for c in &mut cm {
                c.solve_friction(&mut tb, h);
            }
            if jts.len() >= 2 && (iter % 4 == 0 || iter + 1 == vel_iters) {
                joint_pos::solve_points_block(&mut jts, &mut tb, h, true);
            }
            for j in &mut jts {
                j.solve_vel(&mut tb, h);
            }
        }
        // One final normal-only pass so tilted-surface friction never leaves `vn < 0`.
        for c in &mut cm {
            c.solve_normal(&mut tb);
        }
        // Solve the joints once more after that pass, so the substep's velocity
        // solve ends consistent in joints as well as contacts (not normal-last,
        // joints-broken). Friction is deliberately not re-clamped to the lowered
        // `jn` here: measured 2026-12-11, enforcing the cap after the final normal
        // pass applies the undo as a tick-end velocity a resting pole across a
        // trench then carries (0.07 m/s of creep where it lay still; re-solving
        // friction instead gave 0.06-0.15 m/s). A coupled contact+joint block solve
        // is the proper fix; see docs/future-improvements.md.
        for j in &mut jts {
            j.solve_vel(&mut tb, h);
        }
        // Tiny micro-jitter settle for bodies already nearly still on frictional contact
        // (never touches rolling spheres, frictionless ice, carried grips, or moving bodies).
        if !cm.is_empty() && grips.is_empty() {
            let mut active = vec![false; tb.len()];
            let mut any_fric = false;
            for c in &cm {
                if c.jn > 0.0 && c.friction > 0.0 && c.radius_a == 0.0 && c.radius_b == 0.0 {
                    active[c.a] = true;
                    any_fric = true;
                    if let Some(b) = c.b {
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
        for c in &mut cm {
            c.jn_total += c.jn;
        }
        for j in &mut jts {
            j.accumulate_totals();
        }
        for b in &mut tb {
            b.integrate_pose(h);
        }
        for _ in 0..pos_iters {
            for j in &jts {
                j.solve_pos(&mut tb);
            }
            for c in &cm {
                c.solve_pos(&mut tb);
            }
            for b in &mut tb {
                b.update_inertia();
            }
        }
        if !jts.is_empty() {
            for _ in 0..JOINT_POS_ITERS {
                for j in &jts {
                    j.solve_pos(&mut tb);
                }
                for b in &mut tb {
                    b.update_inertia();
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
    manifold::write_back(&cm, contacts, dt, h, group, warm_out);
    joints::write_back(&jts, &mut contacts.joints.list, dt);
}
