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
    let __tf = std::time::Instant::now();
    let mut tb: Vec<TgsBody> = bodies.iter().map(|b| TgsBody::from_body(b)).collect();
    if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs frombody {:.3} ms nb={}", __tf.elapsed().as_secs_f64()*1000.0, bodies.len()); }
    // Share momentum with the added water once, before any substep; from here the
    // effective mass (dry + added) carries forces and impulses.
    for b in &mut tb {
        b.exchange_momentum();
    }
    #[allow(clippy::cast_precision_loss)] // constant 4
    let h = dt / SUBSTEPS as f64;
    let __tmb = std::time::Instant::now();
    let mut cm = manifold::build(&tb, contacts, group, warm_in, h);
    let __tmbe = std::time::Instant::now();
    if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs manifold contacts={} raw={} buildms={:.3}", cm.len(), contacts.list.len(), __tmbe.duration_since(__tmb).as_secs_f64()*1000.0); }
    let __tj = std::time::Instant::now();
    let mut jts = joints::build_joints(&contacts.joints.list, h);
    let mut struts = struts::build_struts(&tb, &contacts.joints.struts);
    let mut grips = struts::build_grips(&contacts.joints.grips);
    if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs jointbuild {:.3} ms jts={} struts={} grips={}", __tj.elapsed().as_secs_f64()*1000.0, jts.len(), struts.len(), grips.len()); }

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

    let __tsub2 = std::time::Instant::now();
    let vel_iters = VEL_ITERS.max(tb.len() * 2).min(64);
    let pos_iters = POS_ITERS.max(tb.len() / 2).min(16);
    if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs group nb={} contacts={} vel_iters={} pos_iters={} substeps={}", tb.len(), contacts.list.len(), vel_iters, pos_iters, SUBSTEPS);
        let mut sp=0.0f64; let mut vv=0.0f64; let mut who=(0usize,0usize); for (i,b) in tb.iter().enumerate() { if b.ang.length()>sp {sp=b.ang.length(); who.0=i;} if b.vel.length()>vv {vv=b.vel.length(); who.1=i;} } eprintln!("tgs spins maxang={:.3}(m{}) maxvel={:.3}(m{}) worlda={:?} worldb={:?}", sp, who.0, vv, who.1, group.get(who.0), group.get(who.1));
        let __as = bodies.iter().filter(|b| b.sleep.asleep).count(); eprintln!("tgs asleep {} of {}", __as, bodies.len());
        let __w = group[who.0]; let __b = &bodies[who.0]; let __sh: Vec<String> = __b.shapes.iter().map(|(_,s)| format!("{:?}", s).chars().take(12).collect()).collect(); eprintln!("tgs spinbody world={} pos={:?} shapes={:?} vel={:?} ang={:?}", __w, __b.structure.position[0], __sh, __b.structure.velocity[0], __b.structure.angular_velocity[0]);
        let mut pairc: std::collections::BTreeMap<(Option<usize>,Option<usize>),usize> = Default::default();
        if std::env::var("DRAGSEG").is_ok() { let mut normc: std::collections::BTreeMap<(i32,i32,i32),usize> = Default::default(); for c in &contacts.list { let n=c.normal*1000.0; *normc.entry(((n.x as i32),(n.y as i32),(n.z as i32))).or_default()+=1; } let mut v: Vec<_> = normc.iter().collect(); v.sort_by_key(|(_, x)| std::cmp::Reverse(*x)); eprintln!("tgs normhist {:?}", &v[..v.len().min(6)]); }
        for c in &contacts.list {
            let ma = match c.a { crate::world::contact::Side::Node{member,..}=>Some(member), _=>None };
            let mb = match c.b { crate::world::contact::Side::Node{member,..}=>Some(member), _=>None };
            *pairc.entry((ma,mb)).or_default()+=1;
        }
        let mut v: Vec<_> = pairc.iter().collect(); v.sort_by_key(|(_, n)| std::cmp::Reverse(*n)); eprintln!("tgs pairs {:?}", &v[..v.len().min(8)]); }
    // Snapshots for the sweeps' convergence early-outs (reused every substep).
    let mut prev_vel = vec![DVec3::ZERO; tb.len()];
    let mut prev_ang = vec![DVec3::ZERO; tb.len()];
    let mut prev_pos = vec![DVec3::ZERO; tb.len()];
    let mut prev_rot = vec![DQuat::IDENTITY; tb.len()];
    for sub in 0..SUBSTEPS {
        let last_sub = sub + 1 == SUBSTEPS;
        let __tsub = std::time::Instant::now();
        for b in &mut tb {
            b.update_inertia();
            b.integrate_forces(h);
        }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs prebodies {:.3} ms sub={}", __tsub.elapsed().as_secs_f64()*1000.0, sub); }
        let __tpre = std::time::Instant::now();
        for c in &mut cm {
            c.prepare_substep(&tb, h, last_sub);
        }
        let __tw = std::time::Instant::now();
        for c in &mut cm {
            c.apply_warm_start(&mut tb);
        }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs warmstart {:.3} ms", __tw.elapsed().as_secs_f64()*1000.0); }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs prep {:.3} ms", __tpre.elapsed().as_secs_f64()*1000.0); }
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
        let __tvl = std::time::Instant::now();
        for iter in 0..vel_iters {
            for (i, b) in tb.iter().enumerate() {
                prev_vel[i] = b.vel;
                prev_ang[i] = b.ang;
            }
            for s in &mut struts {
                s.solve_vel(&mut tb, h);
            }
            for g in &mut grips {
                g.solve_vel(&mut tb, h);
            }
            let __t0 = std::time::Instant::now();
            for c in &mut cm {
                c.solve_normal(&mut tb);
            }
            let __t1 = std::time::Instant::now();
            for c in &mut cm {
                c.solve_friction(&mut tb, h);
            }
            let __t2 = std::time::Instant::now();
            if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs solve normal={:.3} friction={:.3}", __t1.duration_since(__t0).as_secs_f64()*1000.0, __t2.duration_since(__t1).as_secs_f64()*1000.0); }
            if jts.len() >= 2 && (iter % 4 == 0 || iter + 1 == vel_iters) {
                joint_pos::solve_points_block(&mut jts, &mut tb, h, true);
            }
            for j in &mut jts {
                j.solve_vel(&mut tb, h);
            }
            // Converged: the sweep moved nothing by more than the residual
            // tolerance (after at least one block solve, so chains are tight).
            if std::env::var("DRAGSEG").is_ok() && iter == 0 { eprintln!("tgs velstart sub={}", sub); }
            if iter >= 4 {
                let mut delta = 0.0f64;
                for (i, b) in tb.iter().enumerate() {
                    delta = delta
                        .max((b.vel - prev_vel[i]).length())
                        .max((b.ang - prev_ang[i]).length());
                }
                if delta < VEL_EPS {
                    if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs velbreak sub={} iter={} delta={:.2e}", sub, iter, delta); }
                    break;
                }
            }
            if std::env::var("DRAGSEG").is_ok() && iter + 1 == vel_iters { eprintln!("tgs velfull sub={} vel_iters={}", sub, vel_iters); }
        }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs velloop {:.3} ms sub={}", __tvl.elapsed().as_secs_f64()*1000.0, sub); }
        let __tfin = std::time::Instant::now();
        // One final normal-only pass so tilted-surface friction never leaves `vn < 0`.
        for c in &mut cm {
            c.solve_normal(&mut tb);
        }
        // That pass may have lowered `jn` under friction solved against the old one:
        // clamp friction to the new cap, then solve the joints once more, so the
        // substep's velocity solve ends consistent in contacts and joints alike
        // (not normal-last, joints-broken).
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs finalpass {:.3} ms sub={}", __tfin.elapsed().as_secs_f64()*1000.0, sub); }
        let __tsnap = std::time::Instant::now();
        for c in &mut cm {
            c.clamp_friction(&mut tb);
        }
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
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs snapsettle {:.3} ms sub={}", __tsnap.elapsed().as_secs_f64()*1000.0, sub); }
        let __tacc = std::time::Instant::now();
        for c in &mut cm {
            c.jn_total += c.jn;
        }
        for j in &mut jts {
            j.accumulate_totals();
        }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs acc {:.3} ms sub={}", __tacc.elapsed().as_secs_f64()*1000.0, sub); }
        let __tip = std::time::Instant::now();
        for b in &mut tb {
            b.integrate_pose(h);
        }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs integpose {:.3} ms", __tip.elapsed().as_secs_f64()*1000.0); }
        let __tp = std::time::Instant::now();
        let mut __posfull = true;
        for _ in 0..pos_iters {
            for (i, b) in tb.iter().enumerate() {
                prev_pos[i] = b.pos;
                prev_rot[i] = b.rot;
            }
            for j in &jts {
                j.solve_pos(&mut tb);
            }
            for c in &cm {
                c.solve_pos(&mut tb);
            }
            for b in &mut tb {
                b.update_inertia();
            }
            if pos_converged(&tb, &prev_pos, &prev_rot) {
                __posfull = false;
                break;
            }
        }
        if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs posloop {:.3} ms full={}", __tp.elapsed().as_secs_f64()*1000.0, __posfull); }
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
    if std::env::var("DRAGSEG").is_ok() { eprintln!("tgs subloop {:.3} ms", __tsub2.elapsed().as_secs_f64()*1000.0); }

    commit_bodies(bodies, &tb);
    // Friction heat of the sliding contacts, in world body indices.
    for c in cm.iter().filter(|c| c.friction_work_j > 0.0) {
        contacts
            .friction_j
            .push((group[c.a], c.b.map(|b| group[b]), c.friction_work_j));
    }
    manifold::write_back(&cm, contacts, dt, h, group, warm_out);
    joints::write_back(&jts, &mut contacts.joints.list, dt);
}
