//! 3D rendering of composable mechanical primitives, spinning parts, belts, and winch ropes
//! (G3.1, ADR-0045). Uses `DemoMeshes` + `DebugLines` with client-side angle extrapolation.

use crate::demo::DemoMeshes;
use crate::physics_view::add_box;
use creeer_math::glam::{DMat3, DQuat, DVec3, Vec3};
use creeer_math::{Frame64, det};
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use creeer_net::message::{MechBeltView, MechPartView, MechSpec};
use creeer_render::{DebugLines, Instance, Material, Scene};
use creeer_server::client::Connection;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

const IRON: Material = Material::metal([0.36, 0.37, 0.39], 0.45);
const STEEL: Material = Material::metal([0.74, 0.76, 0.78], 0.30);
const TIMBER: Material = Material::dielectric([0.74, 0.56, 0.33], 0.78);
const DARK_WOOD: Material = Material::dielectric([0.46, 0.32, 0.18], 0.82);
const SAIL: Material = Material::dielectric([0.92, 0.89, 0.82], 0.85);
const ROPE: Material = Material::dielectric([0.66, 0.54, 0.34], 0.90);
const BRAKE_RED: Material = Material::dielectric([0.78, 0.24, 0.18], 0.65);

const BELT_GRIP: [f32; 4] = [0.24, 0.18, 0.12, 1.0];
const BELT_SLIP: [f32; 4] = [0.95, 0.46, 0.12, 1.0];
const ROPE_LINE: [f32; 4] = [0.76, 0.63, 0.38, 1.0];
const ROPE_TAUT: [f32; 4] = [0.95, 0.82, 0.45, 1.0];
const SAW_TOOTH: [f32; 4] = [0.90, 0.92, 0.95, 1.0];

/// Draws a unit cylinder scaled to `(radius, length)` along local `+Y`.
#[allow(clippy::cast_possible_truncation)]
fn cyl(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    c: DVec3,
    q: DQuat,
    radius: f64,
    length: f64,
    material: Material,
) {
    scene.add(
        meshes.cylinder,
        Instance {
            frame: Frame64::new(c, q),
            scale: Vec3::new(radius as f32, length as f32, radius as f32),
            material,
            heat: None,
        },
    );
}

fn bx(scene: &mut Scene, meshes: &DemoMeshes, c: DVec3, q: DQuat, half: DVec3, mat: Material) {
    add_box(scene, meshes, DVec3::ZERO, (c, q, half), mat, None);
}

/// Builds an orthonormal basis `(u, v, axis)` with `axis` unit and `u` spun by `angle` (rad).
pub(crate) fn spin_frame(axis: DVec3, angle: f64) -> (DVec3, DVec3, DVec3) {
    let w = axis.normalize_or(DVec3::X);
    let ref_v = if w.y.abs() < 0.9 { DVec3::Y } else { DVec3::Z };
    let u0 = ref_v.cross(w).normalize();
    let v0 = w.cross(u0);
    let (s, c) = det::sin_cos(angle);
    (u0 * c + v0 * s, -u0 * s + v0 * c, w)
}

/// Quaternion aligning local `+Y` with `axis` and local `+X` with `u`.
fn cyl_rot(u: DVec3, axis: DVec3) -> DQuat {
    let y = axis.normalize_or(DVec3::Y);
    let x = (u - y * u.dot(y))
        .try_normalize()
        .unwrap_or_else(|| y.any_orthonormal_vector());
    DQuat::from_mat3(&DMat3::from_cols(x, y, x.cross(y))).normalize()
}

/// Draws every mechanical primitive, belt, and winch rope replicated in `c`.
pub(crate) fn draw(scene: &mut Scene, lines: &mut DebugLines, meshes: &DemoMeshes, c: &Connection) {
    if c.mech.parts.is_empty() && c.mech.belts.is_empty() {
        return;
    }
    let dt_since = c
        .mech_at
        .map_or(0.0, |t| t.elapsed().as_secs_f64().min(0.15));
    let poses = c.poses();
    for p in &c.mech.parts {
        let angle = (p.angle + p.speed * dt_since).rem_euclid(TAU);
        draw_part(scene, lines, meshes, p, angle, &poses);
    }
    for b in &c.mech.belts {
        draw_belt(lines, b);
    }
}

fn draw_part(
    scene: &mut Scene,
    lines: &mut DebugLines,
    meshes: &DemoMeshes,
    p: &MechPartView,
    angle: f64,
    poses: &BTreeMap<EntityId, Pose>,
) {
    let (u, _, w) = spin_frame(p.axis, angle);
    let q = cyl_rot(u, w);
    match p.spec {
        MechSpec::Axle { radius, length } => {
            cyl(scene, meshes, p.pos, q, radius, length, TIMBER);
            bx(
                scene,
                meshes,
                p.pos + u * (radius * 0.92),
                q,
                DVec3::new(0.012, 0.45 * length, 0.014),
                IRON,
            );
            let bq = cyl_rot(w.any_orthonormal_vector(), w);
            let pad = (0.5 * length - 0.06).max(0.0);
            let mat = if p.brake { BRAKE_RED } else { IRON };
            for end in [-pad, pad] {
                bx(
                    scene,
                    meshes,
                    p.pos + w * end,
                    bq,
                    DVec3::new(radius * 1.45, 0.045, radius * 1.45),
                    mat,
                );
            }
        }
        MechSpec::Gear { radius, teeth } => {
            let thick = 0.048;
            cyl(
                scene,
                meshes,
                p.pos,
                q,
                (radius - 0.016).max(0.03),
                thick,
                DARK_WOOD,
            );
            cyl(
                scene,
                meshes,
                p.pos,
                q,
                (radius * 0.35).max(0.03),
                thick * 1.35,
                IRON,
            );
            let n = usize::from(teeth.clamp(6, 48));
            #[allow(clippy::cast_precision_loss)]
            let tooth_w = (TAU * radius / (2.2 * n as f64)).clamp(0.008, 0.035);
            for k in 0..n {
                #[allow(clippy::cast_precision_loss)]
                let a = angle + TAU * (k as f64) / (n as f64);
                let (tu, tv, _) = spin_frame(w, a);
                let tq = DQuat::from_mat3(&DMat3::from_cols(tu, w, tv)).normalize();
                bx(
                    scene,
                    meshes,
                    p.pos + tu * (radius - 0.004),
                    tq,
                    DVec3::new(0.018, thick * 0.46, tooth_w * 0.5),
                    TIMBER,
                );
            }
        }
        MechSpec::Pulley { radius } => {
            let width = 0.065;
            cyl(scene, meshes, p.pos, q, radius * 0.88, width, DARK_WOOD);
            for side in [-0.5 * width, 0.5 * width] {
                cyl(
                    scene,
                    meshes,
                    p.pos + w * side,
                    q,
                    radius * 1.05,
                    0.014,
                    TIMBER,
                );
            }
            bx(
                scene,
                meshes,
                p.pos,
                q,
                DVec3::new(radius * 0.86, width * 0.58, 0.016),
                IRON,
            );
        }
        MechSpec::Crank { arm_radius } => {
            cyl(scene, meshes, p.pos, q, 0.055, 0.06, IRON);
            bx(
                scene,
                meshes,
                p.pos + u * (0.5 * arm_radius),
                q,
                DVec3::new(0.5 * arm_radius, 0.016, 0.022),
                IRON,
            );
            cyl(
                scene,
                meshes,
                p.pos + u * arm_radius + w * 0.08,
                q,
                0.022,
                0.15,
                TIMBER,
            );
        }
        MechSpec::Blades {
            count,
            length,
            chord,
            pitch,
        } => {
            cyl(
                scene,
                meshes,
                p.pos,
                q,
                0.11,
                0.14,
                if p.brake { BRAKE_RED } else { IRON },
            );
            let n = usize::from(count.clamp(2, 12));
            let blade_pitch = if p.brake { 0.0 } else { pitch };
            for k in 0..n {
                #[allow(clippy::cast_precision_loss)]
                let a = angle + TAU * (k as f64) / (n as f64);
                let (bu, bv, _) = spin_frame(w, a);
                let spar_q = DQuat::from_mat3(&DMat3::from_cols(bu, w, bv)).normalize();
                bx(
                    scene,
                    meshes,
                    p.pos + bu * (0.5 * length),
                    spar_q,
                    DVec3::new(0.5 * length, 0.028, 0.028),
                    DARK_WOOD,
                );
                let (sp, cp) = det::sin_cos(blade_pitch);
                let sail_n = (w * cp + bv * sp).normalize();
                let sail_c = bu.cross(sail_n).normalize();
                let sail_q = DQuat::from_mat3(&DMat3::from_cols(bu, sail_n, sail_c)).normalize();
                let sail_len = 0.78 * length;
                bx(
                    scene,
                    meshes,
                    p.pos + bu * (0.22 * length + 0.5 * sail_len) + sail_c * (0.35 * chord),
                    sail_q,
                    DVec3::new(0.5 * sail_len, 0.008, 0.5 * chord),
                    SAIL,
                );
            }
        }
        MechSpec::Winch { radius, .. } => {
            let width = 0.28;
            cyl(scene, meshes, p.pos, q, radius, width, ROPE);
            let flange = if p.brake { BRAKE_RED } else { DARK_WOOD };
            for side in [-0.5 * width, 0.5 * width] {
                cyl(
                    scene,
                    meshes,
                    p.pos + w * side,
                    q,
                    radius * 1.4,
                    0.022,
                    flange,
                );
            }
            let up = p.pos.normalize_or(DVec3::Y);
            let end = p
                .hooked
                .and_then(|id| poses.get(&id).map(|pose| pose.position))
                .unwrap_or_else(|| p.pos - up * p.rope_out.min(4.0));
            lines.line(
                p.pos,
                end,
                if p.tension > 20.0 {
                    ROPE_TAUT
                } else {
                    ROPE_LINE
                },
            );
            let dir = end - p.pos;
            let len = dir.length();
            if len > 0.05 {
                let rq = cyl_rot(dir.any_orthonormal_vector(), dir / len);
                cyl(scene, meshes, 0.5 * (p.pos + end), rq, 0.011, len, ROPE);
            }
        }
        MechSpec::Cam { lift, arm_len, .. } => {
            cyl(scene, meshes, p.pos, q, 0.09, 0.07, IRON);
            bx(
                scene,
                meshes,
                p.pos + u * 0.08,
                q,
                DVec3::new(0.08, 0.032, 0.04),
                STEEL,
            );
            let up = p.pos.normalize_or(DVec3::Y);
            let side = up.cross(w).try_normalize().unwrap_or(u);
            let head = p.pos + side * (0.45 * arm_len) + up * (p.cam_lift * lift - 0.35 * arm_len);
            let pivot = p.pos - side * (0.45 * arm_len);
            let beam = head - pivot;
            let blen = beam.length().max(0.1);
            let bq = cyl_rot(w, beam / blen);
            bx(
                scene,
                meshes,
                0.5 * (pivot + head),
                bq,
                DVec3::new(0.04, 0.5 * blen, 0.045),
                TIMBER,
            );
            bx(scene, meshes, head, bq, DVec3::new(0.09, 0.11, 0.09), IRON);
        }
        MechSpec::Saw { radius } => {
            cyl(scene, meshes, p.pos, q, radius, 0.008, STEEL);
            cyl(scene, meshes, p.pos, q, radius * 0.25, 0.03, IRON);
            for k in 0..12 {
                #[allow(clippy::cast_precision_loss)]
                let a = angle + TAU * (k as f64) / 12.0;
                let (tu, _, _) = spin_frame(w, a);
                lines.line(
                    p.pos + tu * (radius * 0.85),
                    p.pos + tu * (radius * 1.04),
                    SAW_TOOTH,
                );
            }
        }
    }
}

fn draw_belt(lines: &mut DebugLines, b: &MechBeltView) {
    let span = b.b_pos - b.a_pos;
    let dist = span.length();
    if dist < 1e-4 {
        return;
    }
    let dir = span / dist;
    let perp = b
        .axis
        .cross(dir)
        .try_normalize()
        .unwrap_or_else(|| dir.any_orthonormal_vector());
    let col = if b.slipping { BELT_SLIP } else { BELT_GRIP };
    for s in [-1.0, 1.0] {
        let off_a = perp * (s * b.a_radius);
        let off_b = perp * (s * b.b_radius);
        lines.line(b.a_pos + off_a, b.b_pos + off_b, col);
        let w = b.axis * 0.016;
        lines.line(b.a_pos + off_a + w, b.b_pos + off_b + w, col);
        lines.line(b.a_pos + off_a - w, b.b_pos + off_b - w, col);
    }
}
