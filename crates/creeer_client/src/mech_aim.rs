//! Crosshair raycasting, attachment-first hit priority, gear-mesh alignment checks, and
//! telemetry strings for mounted mechanical primitives (G3.1, ADR-0045).

use crate::mech_view::spin_frame;
use creeer_math::glam::DVec3;
use creeer_net::message::{MechBeltView, MechPartView, MechSpec};
use creeer_render::Camera;
use creeer_server::client::Connection;
use std::f64::consts::TAU;

/// Result of aiming at a mounted mechanical part or belt.
#[derive(Clone, Debug)]
pub(crate) enum MechHit {
    Part { part: MechPartView },
    Belt { belt: MechBeltView },
}

/// Max interaction distance for mechanical parts (m).
pub(crate) const MECH_REACH: f64 = 5.5;

/// Finds the nearest mechanical part or belt hit by `camera`'s crosshair ray within `MECH_REACH`.
/// Interactive attachments (`Crank`, `Winch`, `Blades`, `Gear`, `Pulley`, `Cam`, `Saw`) take
/// priority over parent `Axle`s so aiming at a crank or winch never accidentally brakes its shaft.
pub(crate) fn aim_mech(camera: &Camera, c: &Connection) -> Option<MechHit> {
    let origin = camera.position;
    let dir = camera.forward();
    let dt_since = c
        .mech_at
        .map_or(0.0, |t| t.elapsed().as_secs_f64().min(0.15));
    let mut best_attach: Option<(f64, MechHit)> = None;
    let mut best_axle: Option<(f64, MechHit)> = None;
    for part in &c.mech.parts {
        match &part.spec {
            MechSpec::Axle { radius, length } => {
                let (radius, length) = (*radius, *length);
                let half = 0.5 * length;
                let a = part.pos - part.axis * half;
                let b = part.pos + part.axis * half;
                let hit_r = (radius + 0.055).max(0.09);
                if let Some((t, _)) = ray_segment(origin, dir, a, b, hit_r)
                    && t <= MECH_REACH
                    && best_axle.as_ref().is_none_or(|(bt, _)| t < *bt)
                {
                    best_axle = Some((t, MechHit::Part { part: part.clone() }));
                }
            }
            MechSpec::Crank { arm_radius } => {
                let arm_radius = *arm_radius;
                // Hit-test both the crank hub and the live spinning handle grip.
                let angle = (part.angle + part.speed * dt_since).rem_euclid(TAU);
                let (u, _, w) = spin_frame(part.axis, angle);
                let handle = part.pos + u * arm_radius - w * 0.09;
                let t_hub = ray_sphere(origin, dir, part.pos, (arm_radius + 0.06).max(0.26));
                let t_grip = ray_sphere(origin, dir, handle, 0.16);
                let t = match (t_hub, t_grip) {
                    (Some((a, _)), Some((b, _))) => Some(a.min(b)),
                    (Some((a, _)), None) | (None, Some((a, _))) => Some(a),
                    (None, None) => None,
                };
                if let Some(t) = t
                    && t <= MECH_REACH
                    && best_attach.as_ref().is_none_or(|(bt, _)| t < *bt)
                {
                    best_attach = Some((t, MechHit::Part { part: part.clone() }));
                }
            }
            _ => {
                let hit_r = hit_radius(&part.spec);
                if let Some((t, _)) = ray_sphere(origin, dir, part.pos, hit_r)
                    && t <= MECH_REACH
                    && best_attach.as_ref().is_none_or(|(bt, _)| t < *bt)
                {
                    best_attach = Some((t, MechHit::Part { part: part.clone() }));
                }
            }
        }
    }
    if let Some((_, hit)) = best_attach {
        return Some(hit);
    }
    let mut best = best_axle;
    for &belt in &c.mech.belts {
        if let Some((t, _)) = ray_segment(origin, dir, belt.a_pos, belt.b_pos, 0.08)
            && t <= MECH_REACH
            && best.as_ref().is_none_or(|(bt, _)| t < *bt)
        {
            best = Some((t, MechHit::Belt { belt }));
        }
    }
    best.map(|(_, h)| h)
}

/// Finds the nearest axle hit by the crosshair ray (even if another attachment is on it),
/// returning `(axle_part, axial_offset_along_shaft)`.
pub(crate) fn aim_axle(camera: &Camera, c: &Connection) -> Option<(MechPartView, f64)> {
    let origin = camera.position;
    let dir = camera.forward();
    let mut best: Option<(f64, MechPartView, f64)> = None;
    for part in &c.mech.parts {
        let MechSpec::Axle { radius, length } = &part.spec else {
            continue;
        };
        let (radius, length) = (*radius, *length);
        let half = 0.5 * length;
        let a = part.pos - part.axis * half;
        let b = part.pos + part.axis * half;
        if let Some((t, pt)) = ray_segment(origin, dir, a, b, (radius + 0.14).max(0.18))
            && t <= MECH_REACH
            && best.as_ref().is_none_or(|(bt, ..)| t < *bt)
        {
            let along = (pt - part.pos).dot(part.axis).clamp(-half, half);
            // Snap axial offset to 5 cm increments for clean gear/pulley alignment.
            let along = (along * 20.0).round() / 20.0;
            best = Some((t, part.clone(), along));
        }
    }
    best.map(|(_, p, along)| (p, along))
}

/// Checks whether a candidate spur gear of `radius` at `(pos, axis)` on `axle_id` auto-meshes
/// with an existing gear on another parallel shaft, returning that partner's position if so.
pub(crate) fn meshes_with(
    c: &Connection,
    axle_id: u32,
    pos: DVec3,
    axis: DVec3,
    radius: f64,
) -> Option<MechPartView> {
    for g in &c.mech.parts {
        let MechSpec::Gear { radius: rb, .. } = &g.spec else {
            continue;
        };
        let rb = *rb;
        if g.axle == Some(axle_id) {
            continue;
        }
        if g.axis.dot(axis).abs() < 0.985 {
            continue;
        }
        let diff = g.pos - pos;
        let axial = diff.dot(axis).abs();
        let radial = (diff - axis * diff.dot(axis)).length();
        if axial <= 0.10 && (radial - (radius + rb)).abs() <= 0.035 {
            return Some(g.clone());
        }
    }
    None
}

/// Readable crosshair telemetry string for an aimed mechanical part or belt.
pub(crate) fn describe(hit: MechHit) -> String {
    match hit {
        MechHit::Belt { belt, .. } => {
            if belt.slipping {
                "Belt drive · SLIPPING (U: remove)".into()
            } else {
                "Belt drive · gripping (U: remove)".into()
            }
        }
        MechHit::Part { part, .. } => {
            let rpm = part.speed * 60.0 / TAU;
            let watts = (part.torque * part.speed).abs();
            match part.spec {
                MechSpec::Axle { length, .. } => {
                    let b = if part.brake { "BRAKED" } else { "free" };
                    format!(
                        "Shaft ({length:.1} m) · {rpm:+.0} rpm · {watts:.0} W · {b} (Click: brake)"
                    )
                }
                MechSpec::Gear { teeth, .. } => {
                    format!(
                        "Spur Gear {teeth}T · {rpm:+.0} rpm · {:.1} N·m",
                        part.torque
                    )
                }
                MechSpec::Pulley { radius } => {
                    format!("Pulley ({:.0} cm) · {rpm:+.0} rpm", radius * 200.0)
                }
                MechSpec::Crank { .. } => {
                    format!("Hand Crank · {rpm:+.0} rpm · Hold Click to turn (Shift: rev)")
                }
                MechSpec::Blades { count, length, .. } => {
                    let lock = if part.brake { "FEATHERED" } else { "running" };
                    format!(
                        "Wind Blades ({count}×{length:.1} m) · {rpm:+.0} rpm · {watts:.0} W · {lock} (Click: feather)"
                    )
                }
                MechSpec::Winch { .. } => {
                    let b = if part.brake { "BRAKE ON" } else { "free" };
                    format!(
                        "Winch · rope {:.2} m · {:.0} N · {b} (Click: brake)",
                        part.rope_out, part.tension
                    )
                }
                MechSpec::Cam { hammer_mass, .. } => {
                    format!("Trip Hammer ({hammer_mass:.0} kg) · {rpm:+.0} rpm")
                }
                MechSpec::Saw { .. } => {
                    let state = if part.speed.abs() >= creeer_sim::mech_world::SAW_MIN_OMEGA {
                        "cutting"
                    } else {
                        "too slow"
                    };
                    format!("Circular Saw · {rpm:+.0} rpm ({state})")
                }
                MechSpec::CrankPin { offset } => {
                    format!("Crank Pin ({:.2} m throw)", 2.0 * offset)
                }
                MechSpec::Slider { mass, pitman_len } => {
                    format!(
                        "Slider Frame ({mass:.0} kg, pitman {pitman_len:.2} m) · {:.2} m/s",
                        part.speed
                    )
                }
            }
        }
    }
}

fn hit_radius(spec: &MechSpec) -> f64 {
    match spec {
        MechSpec::Axle { radius, .. } => (*radius + 0.055).max(0.09),
        MechSpec::Gear { radius, .. }
        | MechSpec::Pulley { radius }
        | MechSpec::Saw { radius, .. } => radius.max(0.14),
        MechSpec::Crank { arm_radius } => (*arm_radius + 0.08).max(0.28),
        MechSpec::Blades { .. } => 0.32,
        MechSpec::Winch { radius, .. } => (*radius + 0.14).max(0.24),
        MechSpec::Cam { .. } => 0.24,
        MechSpec::CrankPin { offset } => (*offset + 0.08).max(0.2),
        MechSpec::Slider { pitman_len, .. } => (0.5 * *pitman_len).max(0.2),
    }
}

fn ray_sphere(o: DVec3, d: DVec3, c: DVec3, r: f64) -> Option<(f64, DVec3)> {
    let m = o - c;
    let b = m.dot(d);
    let disc = b * b - (m.length_squared() - r * r);
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()).max(0.0);
    (b < 0.0 || m.length_squared() <= r * r).then(|| (t, o + d * t))
}

fn ray_segment(o: DVec3, d: DVec3, a: DVec3, b: DVec3, r: f64) -> Option<(f64, DVec3)> {
    let ab = b - a;
    let l2 = ab.length_squared().max(1e-12);
    let da = d.dot(ab);
    let w = o - a;
    let denom = l2 - da * da;
    let s = if denom.abs() < 1e-12 * l2 {
        (w.dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        ((w.dot(ab) - da * d.dot(w)) / denom).clamp(0.0, 1.0)
    };
    let on = a + ab * s;
    let t = (on - o).dot(d);
    if t < 0.0 {
        return None;
    }
    let pt = o + d * t;
    ((pt - on).length() <= r).then_some((t, pt))
}
