//! Crosshair raycasting, gear-mesh alignment checks, and telemetry strings for mounted
//! mechanical primitives (G3.1, ADR-0045).

use creeer_math::glam::DVec3;
use creeer_net::message::{MechBeltView, MechPartView, MechSpec};
use creeer_render::Camera;
use creeer_server::client::Connection;
use std::f64::consts::TAU;

/// Result of aiming at a mounted mechanical part or belt.
#[derive(Clone, Copy, Debug)]
pub(crate) enum MechHit {
    Part { part: MechPartView },
    Belt { belt: MechBeltView },
}

/// Max interaction distance for mechanical parts (m).
pub(crate) const MECH_REACH: f64 = 5.5;

/// Finds the nearest mechanical part or belt hit by `camera`'s crosshair ray within `MECH_REACH`.
pub(crate) fn aim_mech(camera: &Camera, c: &Connection) -> Option<MechHit> {
    let origin = camera.position;
    let dir = camera.forward();
    let mut best: Option<(f64, MechHit)> = None;
    for &part in &c.mech.parts {
        let hit_r = hit_radius(part.spec);
        let t = match part.spec {
            MechSpec::Axle { length, .. } => {
                let half = 0.5 * length;
                let a = part.pos - part.axis * half;
                let b = part.pos + part.axis * half;
                let Some((t, _)) = ray_segment(origin, dir, a, b, hit_r) else {
                    continue;
                };
                t
            }
            _ => {
                let Some((t, _)) = ray_sphere(origin, dir, part.pos, hit_r) else {
                    continue;
                };
                t
            }
        };
        if t <= MECH_REACH && best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, MechHit::Part { part }));
        }
    }
    for &belt in &c.mech.belts {
        if let Some((t, _)) = ray_segment(origin, dir, belt.a_pos, belt.b_pos, 0.08)
            && t <= MECH_REACH
            && best.is_none_or(|(bt, _)| t < bt)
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
    for &part in &c.mech.parts {
        let MechSpec::Axle { radius, length } = part.spec else {
            continue;
        };
        let half = 0.5 * length;
        let a = part.pos - part.axis * half;
        let b = part.pos + part.axis * half;
        if let Some((t, pt)) = ray_segment(origin, dir, a, b, (radius + 0.14).max(0.18))
            && t <= MECH_REACH
            && best.is_none_or(|(bt, ..)| t < bt)
        {
            let along = (pt - part.pos).dot(part.axis).clamp(-half, half);
            // Snap axial offset to 5 cm increments for clean gear/pulley alignment.
            let along = (along * 20.0).round() / 20.0;
            best = Some((t, part, along));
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
    for &g in &c.mech.parts {
        let MechSpec::Gear { radius: rb, .. } = g.spec else {
            continue;
        };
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
            return Some(g);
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
                    format!("Shaft ({length:.1} m) · {rpm:+.0} rpm · {watts:.0} W")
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
                        "Wind Blades ({count}×{length:.1} m) · {rpm:+.0} rpm · {watts:.0} W · {lock}"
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
            }
        }
    }
}

fn hit_radius(spec: MechSpec) -> f64 {
    match spec {
        MechSpec::Axle { radius, .. } => (radius + 0.08).max(0.12),
        MechSpec::Gear { radius, .. } | MechSpec::Pulley { radius } | MechSpec::Saw { radius } => {
            radius.max(0.14)
        }
        MechSpec::Crank { arm_radius } => (arm_radius + 0.08).max(0.28),
        MechSpec::Blades { .. } => 0.35,
        MechSpec::Winch { radius, .. } => (radius + 0.14).max(0.24),
        MechSpec::Cam { .. } => 0.25,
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
