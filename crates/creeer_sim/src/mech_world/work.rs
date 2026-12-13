//! Physical torque, force, and end-effector laws for G3.1 primitives (ADR-0045).

use creeer_math::det;
use creeer_math::glam::DVec3;
use std::f64::consts::{PI, TAU};

/// Stall torque of a human turning a hand crank (N·m; ~125 N on a 0.32 m arm).
pub const CRANK_STALL_TORQUE: f64 = 40.0;
/// Peak sustainable human cranking power (W).
pub const CRANK_PEAK_POWER: f64 = 180.0;
/// No-load cadence ceiling for a hand crank (rad/s; ~105 rpm).
const CRANK_MAX_OMEGA: f64 = 11.0;

/// Minimum angular speed (rad/s) for a circular saw blade to cut timber cleanly (~76 rpm).
pub const SAW_MIN_OMEGA: f64 = 8.0;

/// Human cranking torque (N·m) applied in direction `dir` (`±1.0`) on a crank of `arm_radius` (m)
/// turning at `omega` (rad/s): Hill-like decline to zero at [`CRANK_MAX_OMEGA`], capped by
/// [`CRANK_PEAK_POWER`].
pub fn crank_torque(arm_radius: f64, omega: f64, dir: f64) -> f64 {
    if dir == 0.0 {
        return 0.0;
    }
    let sign = dir.signum();
    let v_along = omega * sign;
    if v_along >= CRANK_MAX_OMEGA {
        return 0.0;
    }
    let scale = (arm_radius / 0.30).clamp(0.5, 1.8);
    let stall = CRANK_STALL_TORQUE * scale;
    // Linear Hill-like falloff with speed, further limited by peak human power.
    let speed_factor = (1.0 - (v_along.max(0.0) / CRANK_MAX_OMEGA)).clamp(0.0, 1.0);
    let mut mag = stall * speed_factor;
    if v_along > 0.5 {
        mag = mag.min(CRANK_PEAK_POWER / v_along);
    }
    sign * mag
}

/// Blade-element aerodynamic / hydrodynamic `(torque_nm, axial_thrust_n)` for `count` radial
/// pitched blades of `length` (m), `chord` (m), and `pitch` (rad) spinning at `omega` (rad/s)
/// about unit `axis` in fluid of velocity `flow` (m/s) and density `rho` (kg/m³).
///
/// Integrates 3 radial stations (`0.35 R`, `0.65 R`, `0.90 R`) so torque peaks near the design
/// tip-speed ratio and naturally self-limits at runaway speed instead of diverging.
pub fn blade_aerodynamics(
    (count, length, chord, pitch): (u8, f64, f64, f64),
    (axis, omega): (DVec3, f64),
    (flow, rho): (DVec3, f64),
) -> (f64, f64) {
    if count == 0 || length <= 0.05 || chord <= 0.01 || rho <= 0.0 {
        return (0.0, 0.0);
    }
    let v_axial = flow.dot(axis);
    // Keep modest drag even in calm air so free-spinning rotors settle naturally.
    let stations = [(0.35, 0.30), (0.65, 0.40), (0.90, 0.30)];
    let mut torque = 0.0;
    let mut thrust = 0.0;
    for (frac, weight) in stations {
        let r = frac * length;
        let dr = weight * length;
        let v_tan = omega * r;
        let v_rel2 = v_axial * v_axial + v_tan * v_tan;
        if v_rel2 < 1e-8 {
            continue;
        }
        let phi = det::atan2(v_axial, v_tan);
        // Angle of attack relative to the blade's pitched chord line.
        let alpha = (phi - pitch).clamp(-PI, PI);
        let (sa, ca) = det::sin_cos(alpha);
        // Thin-sail flat-plate lift & drag coefficients (stall softly near 18–25°).
        let cl = 1.6 * sa * ca;
        let cd = 0.06 + 1.4 * sa * sa;
        let q = 0.5 * rho * v_rel2 * chord * dr;
        let (sp, cp) = det::sin_cos(phi);
        // Tangential (driving) and axial (thrust) force components per blade.
        let f_tan = q * (cl * sp - cd * cp);
        let f_ax = q * (cl * cp + cd * sp);
        torque += f_tan * r;
        thrust += f_ax;
    }
    let n = f64::from(count);
    (torque * n, thrust * n)
}

/// Unilateral taut-rope tension `(tension_n, force_on_load, torque_on_drum)` for a winch drum at
/// `drum_pos` of `radius` (m) with `rope_out` (m) paid out, attached to a load at `load_pos`
/// moving at `load_vel` relative to the drum (`drum_vel`), with drum angular velocity `omega`.
pub fn winch_rope_force(
    (drum_pos, drum_vel): (DVec3, DVec3),
    (radius, rope_out, omega): (f64, f64, f64),
    (load_pos, load_vel, load_mass): (DVec3, DVec3, f64),
) -> (f64, DVec3, f64) {
    let to_drum = drum_pos - load_pos;
    let dist = to_drum.length();
    if dist < 1e-6 || dist <= rope_out {
        return (0.0, DVec3::ZERO, 0.0);
    }
    let dir = to_drum / dist;
    let stretch = dist - rope_out;
    // Damper acts on the load's velocity relative to the drum (avoiding explicit `c·ω·r`
    // instability against a low-inertia drum at 60 Hz).
    let stretch_dot = (drum_vel - load_vel).dot(dir);
    let _ = omega;
    // Stiff hemp/steel rope scaled gently with mass so 60 Hz explicit/semi-implicit stays crisp.
    let k = (load_mass.max(5.0) * 400.0).clamp(4_000.0, 40_000.0);
    let c = 2.0 * 0.7 * (k * load_mass.max(5.0)).sqrt();
    let max_t = 35_000.0;
    let tension = (k * stretch + c * stretch_dot).clamp(0.0, max_t);
    let force_on_load = dir * tension;
    // Winding in (`omega > 0`) decreases `rope_out`, so rope tension resists positive `omega`.
    let torque_on_drum = -tension * radius;
    (tension, force_on_load, torque_on_drum)
}

/// Cam lobe profile from shaft angle `angle` (rad, `[0, 2π)`): returns `(lift_01, dlift_dtheta)`.
/// Lifts smoothly over `[0, 0.82 * TAU)` and falls smoothly over `[0.82 * TAU, TAU)` —
/// continuous everywhere (audit M1): the old instant drop charged ~no work when the
/// shaft was rocked backwards across it, minting `m·g·h` per cycle. A real trip cam's
/// drop face is steep but not discontinuous; this flank is that face at simulation
/// resolution (the rendered lobe contour mirrors it; see the ADR).
pub const CAM_DROP_AT: f64 = 0.82;

pub fn cam_phase(angle: f64) -> (f64, f64) {
    let phase = angle.rem_euclid(TAU) / TAU;
    if phase < CAM_DROP_AT {
        let u = phase / CAM_DROP_AT;
        // Smooth cosine rise from 0 to 1.
        let (s, c) = det::sin_cos(PI * u);
        let lift = 0.5 * (1.0 - c);
        let dlift_dtheta = (0.5 * PI * s) / (CAM_DROP_AT * TAU);
        (lift, dlift_dtheta)
    } else {
        // Smooth cosine fall from 1 back to 0 over the remaining arc.
        let u = (phase - CAM_DROP_AT) / (1.0 - CAM_DROP_AT);
        let (s, c) = det::sin_cos(PI * u);
        let lift = 0.5 * (1.0 + c);
        let dlift_dtheta = -(0.5 * PI * s) / ((1.0 - CAM_DROP_AT) * TAU);
        (lift, dlift_dtheta)
    }
}

/// Gravity load torque (N·m) on a trip-hammer cam shaft while lifting `hammer_mass` (kg)
/// by `lift` (m) under gravity `g` (m/s²), the hammer's peak lift since its last drop,
/// and a strike if the hammer fell this tick:
/// returns `(lift, peak, load_torque, strike)` with `strike = (energy_j, impulse_n_s)`.
///
/// The follower contact is unilateral (audit M1). While the cam lifts the hammer —
/// the rise in either direction, and the fall traversed backwards — the load is the
/// conservative `-m·g·h·dlift/dθ`. Traversing the fall forward the hammer drops away
/// from the flank (its weight leaves the shaft entirely: no returned work, or the
/// strike would be paid twice) and lands at the fall's end, striking with the energy
/// of the height it was lifted to (`peak`), which the shaft demonstrably paid.
/// `angle` is the wrapped shaft angle at this tick's start `[0, 2π)`; `speed`/`dt`
/// reconstruct where it stood last tick to detect the forward fall-end crossing.
pub fn cam_step(
    peak: f64,
    angle: f64,
    speed: f64,
    dt: f64,
    lift_m: f64,
    hammer_mass: f64,
    g: f64,
) -> (f64, f64, f64, Option<(f64, f64)>) {
    let wrapped = angle.rem_euclid(TAU);
    let phase = wrapped / TAU;
    let (lift, dlift_dtheta) = cam_phase(wrapped);
    let on_fall = phase >= CAM_DROP_AT;
    let forward = speed > 0.0;
    // Peak hammer height since the last drop. Lowering the hammer backwards
    // down the rise returns its potential to the shaft, so the peak follows
    // it down; every other traverse can only raise the height (or hold it
    // while the hammer falls free along the flank).
    let mut peak = if speed < 0.0 && !on_fall {
        lift
    } else {
        peak.max(lift)
    };
    let load_torque = if on_fall && forward {
        0.0
    } else {
        -hammer_mass * g * lift_m * dlift_dtheta
    };
    // Forward crossing of the fall's end (the wrap at angle 0): the hammer,
    // falling free since the flank left it, meets the anvil.
    let crossed_fall_end = forward && wrapped - speed * dt < 0.0;
    let strike = if crossed_fall_end && peak > 1e-9 {
        let h = peak * lift_m;
        let energy = hammer_mass * g * h;
        let v_hit = (2.0 * g * h).max(0.0).sqrt();
        peak = 0.0;
        Some((energy, hammer_mass * v_hit))
    } else {
        None
    };
    (lift, peak, load_torque, strike)
}

/// Computes external torques (cranks, blades, winch rope tension, cam lift, saw drag) and
/// emits reactions, cam drop impulses, and saw cuts into `out`.
pub(super) fn gather_work(
    parts: &mut std::collections::BTreeMap<super::types::MechId, super::types::MechPart>,
    ctx: &super::types::StepContext,
    host_pose: &impl Fn(u32, u32) -> Option<super::types::HostPose>,
    axle_torque: &mut std::collections::BTreeMap<super::types::MechId, f64>,
    axle_load: &mut std::collections::BTreeMap<super::types::MechId, f64>,
    axle_brake_cap: &mut std::collections::BTreeMap<super::types::MechId, f64>,
    out: &mut super::types::StepOutput,
) {
    use super::types::{CamStrike, MechKind, MechReaction, MountHost, RotorGeom, SawHit};
    // Gravity is a field: each part works in the sample taken at its own
    // pose when the provider gave one (audit m5), else the context default.
    let gravity_for = |id: super::types::MechId| {
        ctx.part_gravity
            .iter()
            .find(|(p, _)| *p == id)
            .map(|(_, grav)| *grav)
            .unwrap_or(ctx.gravity)
    };
    let ids: Vec<_> = parts.keys().copied().collect();
    for id in ids {
        let p = parts[&id].clone();
        // A part on an absent (parked) host is frozen with its island: it winds no rope,
        // strikes nothing and pushes nothing while its frame is away (mech #1).
        if let MountHost::Entity(e, node) = p.host
            && host_pose(e, node).is_none()
        {
            continue;
        }
        let axle_id = p.axle.unwrap_or(p.id);
        match p.kind {
            MechKind::Crank { arm_radius } => {
                for &(cid, dir) in &ctx.cranks {
                    if cid == id {
                        *axle_torque.entry(axle_id).or_default() +=
                            crank_torque(arm_radius, p.speed, dir);
                    }
                }
            }
            MechKind::Blades {
                count,
                length,
                chord,
                pitch,
                rotor,
            } => {
                if p.brake {
                    continue;
                }
                // The flow at this rotor, sampled by the provider for this
                // tick: wind in air, still water in the sea, a flume's
                // discharge and head, a surveyed stream. No sample (or a
                // nonsense one) means still fluid — never a sea-radius guess.
                let sample = ctx.rotor_flow.iter().find(|s| {
                    s.part == id
                        && s.velocity.is_finite()
                        && s.density.is_finite()
                        && s.density > 0.0
                        && s.discharge.is_finite()
                        && s.head.is_finite()
                        && s.immersion.is_finite()
                });
                let (tau, thrust) = match (rotor, sample) {
                    (RotorGeom::Sail, Some(s)) => blade_aerodynamics(
                        (count, length, chord, pitch),
                        (p.world_axis, p.speed),
                        (s.velocity, s.density),
                    ),
                    (RotorGeom::Float, Some(s)) => (
                        super::rotor::float_wheel_torque(
                            (count, length, chord, pitch),
                            (p.world_axis, p.angle, p.speed, gravity_for(id)),
                            (s.velocity, s.density, s.immersion),
                        ),
                        0.0,
                    ),
                    (
                        RotorGeom::Pocket {
                            pockets,
                            pocket_volume,
                            spill_angle,
                        },
                        Some(s),
                    ) => (
                        super::rotor::pocket_wheel_torque(
                            (pockets, pocket_volume, spill_angle, length, chord),
                            (p.world_axis, p.angle, p.speed, gravity_for(id)),
                            (s.discharge, s.head, s.immersion, s.density),
                        ),
                        0.0,
                    ),
                    _ => (0.0, 0.0),
                };
                *axle_load.entry(axle_id).or_default() += tau;
                if let MountHost::Entity(e, _) = p.host
                    && thrust.abs() > 1e-4
                {
                    out.reactions.push(MechReaction {
                        entity: e,
                        force: p.world_axis * thrust,
                        torque: DVec3::ZERO,
                        at: p.world_pos,
                    });
                }
            }
            MechKind::Winch { radius, max_rope } => {
                // A hooked load with no probe (parked, destroyed-so-far-seen, or out of the
                // probe set) holds the rope fast: the drum neither winds blind nor draws
                // tension, so nothing jumps when the load comes back (mech #12).
                let load_absent = p.hooked.is_some()
                    && !ctx
                        .bodies
                        .iter()
                        .any(|b| Some((b.entity, b.node)) == p.hooked);
                let next_out = if load_absent {
                    p.rope_out
                } else {
                    (p.rope_out - p.speed * radius * ctx.dt).clamp(0.15, max_rope)
                };
                let drum_vel = match p.host {
                    MountHost::Entity(e, node) => {
                        host_pose(e, node).map_or(DVec3::ZERO, |h| h.velocity)
                    }
                    MountHost::World => DVec3::ZERO,
                };
                let mut tension = 0.0;
                if let Some(hooked @ (entity, node)) = p.hooked
                    && let Some(body) = ctx
                        .bodies
                        .iter()
                        .find(|b| (b.entity, b.node) == (entity, node))
                {
                    let (t, force_load, tau) = winch_rope_force(
                        (p.world_pos, drum_vel),
                        (radius, next_out, p.speed),
                        (body.position, body.velocity, body.mass),
                    );
                    tension = t;
                    if t > 0.0 {
                        *axle_load.entry(axle_id).or_default() += tau;
                        out.reactions.push(MechReaction {
                            entity,
                            force: force_load,
                            torque: DVec3::ZERO,
                            at: body.position,
                        });
                        if let MountHost::Entity(e, _) = p.host {
                            out.reactions.push(MechReaction {
                                entity: e,
                                force: -force_load,
                                torque: DVec3::ZERO,
                                at: p.world_pos,
                            });
                        }
                    }
                }
                if load_absent {
                    // The unseen load still holds the rope's end: lock the drum against it
                    // (the same arrest as the rope's bitter end), tensionless meanwhile.
                    let cap = axle_brake_cap.entry(axle_id).or_default();
                    *cap = cap.max(super::topology::BRAKE_CAPACITY);
                }
                // Implicit Coulomb rope-on-drum drag when slack + bitter-end / top-stop arrest
                // solved via the axle clutch (zero overshoot, stops dead at 0.0 rad/s).
                if tension <= 1.0 && p.speed.abs() > 1e-4 {
                    let cap = axle_brake_cap.entry(axle_id).or_default();
                    *cap = cap.max(6.0);
                }
                if (next_out >= max_rope - 1e-3 && p.speed < 0.0)
                    || (next_out <= 0.16 && p.speed > 0.0)
                {
                    let cap = axle_brake_cap.entry(axle_id).or_default();
                    *cap = cap.max(super::topology::BRAKE_CAPACITY);
                }
                if let Some(mp) = parts.get_mut(&id) {
                    mp.rope_out = next_out;
                    mp.tension = tension;
                }
            }
            MechKind::Cam {
                lift,
                hammer_mass,
                arm_len,
            } => {
                let grav = gravity_for(id);
                let g = grav.length().max(1e-6);
                let down = grav.normalize_or(DVec3::NEG_Y);
                let (new_lift, new_peak, tau, strike) = cam_step(
                    p.cam_peak,
                    p.angle,
                    p.speed,
                    ctx.dt,
                    lift,
                    hammer_mass,
                    g,
                );
                *axle_load.entry(axle_id).or_default() += tau;
                if let Some(mp) = parts.get_mut(&id) {
                    mp.cam_lift = new_lift;
                    mp.cam_peak = new_peak;
                }
                if let Some((energy, mag)) = strike {
                    let anvil = p.world_pos + down * arm_len;
                    let target = ctx
                        .bodies
                        .iter()
                        .filter(|b| (b.position - anvil).length() < b.radius + 0.35)
                        .min_by(|a, b| {
                            (a.position - anvil)
                                .length_squared()
                                .total_cmp(&(b.position - anvil).length_squared())
                        })
                        .map(|b| b.entity);
                    out.strikes.push(CamStrike {
                        cam_id: id,
                        target,
                        at: anvil,
                        impulse: down * mag,
                        energy,
                    });
                }
            }
            MechKind::Saw { radius, .. } => {
                if p.speed.abs() < SAW_MIN_OMEGA {
                    continue;
                }
                for b in &ctx.bodies {
                    if !b.is_timber {
                        continue;
                    }
                    let off = b.position - p.world_pos;
                    let axial = off.dot(p.world_axis).abs();
                    let radial = (off - p.world_axis * off.dot(p.world_axis)).length();
                    if axial <= 0.08 + b.radius * 0.4 && radial <= radius + b.radius {
                        // Resisting torque (N·m) on the axle; its shaft power
                        // `|ω·τ|` (W) is the cutting energy this tick's contact
                        // can deliver, carried to the server on the hit.
                        let resist = -p.speed.signum() * 14.0 * radius;
                        *axle_load.entry(axle_id).or_default() += resist;
                        out.saw_hits.push(SawHit {
                            saw_id: id,
                            entity: b.entity,
                            power_w: (p.speed * resist).abs(),
                        });
                    }
                }
            }
            // A crank pin is geometry on its shaft; a slider's guide friction
            // and brake are drivetrain elements, not external work.
            MechKind::Axle { .. }
            | MechKind::Gear { .. }
            | MechKind::Pulley { .. }
            | MechKind::CrankPin { .. }
            | MechKind::Slider { .. } => {}
        }
    }
}
