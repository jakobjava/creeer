//! Part-specific 3D drawing helpers for mechanical primitives (blades, winches, cams, belts).

use crate::demo::DemoMeshes;
use crate::mech_meshes::MechMeshes;
use crate::mech_view::{
    BELT_SLIP_MAT, BRAKE_RED, DARK_WOOD, IRON, LEATHER, ROPE, ROPE_LINE, ROPE_TAUT, SAIL, TIMBER,
    bx, cyl, cyl_rot, frame_rot, solid, spin_frame,
};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use creeer_net::message::{MechBeltView, MechPartView};
use creeer_render::{DebugLines, MeshArena, Scene};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_blades(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    p: &MechPartView,
    q: DQuat,
    w: DVec3,
    angle: f64,
    count: u8,
    length: f64,
    chord: f64,
    pitch: f64,
) {
    let hub_mat = if p.brake { BRAKE_RED } else { IRON };
    cyl(scene, meshes, p.pos, q, 0.12, 0.16, hub_mat);
    let n = usize::from(count.clamp(2, 12));
    let blade_pitch = if p.brake { 0.0 } else { pitch };
    let (sp, cp) = det::sin_cos(blade_pitch);
    let sail_start = 0.24 * length;
    let sail_len = 0.74 * length;
    for k in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let a = angle + TAU * (k as f64) / (n as f64);
        let (bu, bv, _) = spin_frame(w, a);
        let spar_q = frame_rot(bu, bv);
        bx(
            scene,
            meshes,
            p.pos + bu * (0.5 * length),
            spar_q,
            DVec3::new(0.5 * length, 0.026, 0.026),
            DARK_WOOD,
        );
        let sail_c = (bv * cp - w * sp).normalize();
        let sail_q = frame_rot(bu, sail_c);
        bx(
            scene,
            meshes,
            p.pos + bu * (sail_start + 0.5 * sail_len) + sail_c * (0.48 * chord),
            sail_q,
            DVec3::new(0.5 * sail_len, 0.5 * chord, 0.008),
            SAIL,
        );
        for frac in [0.28, 0.60, 0.94] {
            bx(
                scene,
                meshes,
                p.pos + bu * (frac * length) + sail_c * (0.46 * chord),
                sail_q,
                DVec3::new(0.015, 0.48 * chord, 0.016),
                DARK_WOOD,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_winch(
    scene: &mut Scene,
    lines: &mut DebugLines,
    meshes: &DemoMeshes,
    p: &MechPartView,
    q: DQuat,
    w: DVec3,
    radius: f64,
    poses: &BTreeMap<EntityId, Pose>,
) {
    let width = 0.30;
    cyl(scene, meshes, p.pos, q, radius, width, ROPE);
    let flange = if p.brake { BRAKE_RED } else { DARK_WOOD };
    for side in [-0.5 * width, 0.5 * width] {
        cyl(
            scene,
            meshes,
            p.pos + w * side,
            q,
            radius * 1.42,
            0.026,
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
        cyl(scene, meshes, 0.5 * (p.pos + end), rq, 0.012, len, ROPE);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_cam(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    mech_meshes: &mut MechMeshes,
    arena: &mut MeshArena,
    p: &MechPartView,
    angle: f64,
    w: DVec3,
    lift: f64,
    arm_len: f64,
) {
    let up = p.pos.normalize_or(DVec3::Y);
    let side = up
        .cross(w)
        .try_normalize()
        .unwrap_or_else(|| w.any_orthonormal_vector());
    let (s, c) = det::sin_cos(angle);
    let lobe_u = (side * c + w.cross(side) * s).normalize();
    let cam_q = cyl_rot(lobe_u, w);
    let cam_mesh = mech_meshes.cam(arena, lift);
    solid(scene, cam_mesh, p.pos, cam_q, IRON);

    let anvil_drop = arm_len * 0.92;
    let pivot = p.pos - side * (0.55 * arm_len) - up * (0.45 * anvil_drop);
    let head = p.pos + up * (p.cam_lift * lift - anvil_drop);
    let beam = head - pivot;
    let blen = beam.length().max(0.15);
    let bq = cyl_rot(w, beam / blen);
    bx(
        scene,
        meshes,
        0.5 * (pivot + head),
        bq,
        DVec3::new(0.036, 0.52 * blen, 0.044),
        TIMBER,
    );
    let post_h = 0.52;
    let post_q = cyl_rot(side, up);
    bx(
        scene,
        meshes,
        pivot - up * (0.5 * post_h),
        post_q,
        DVec3::new(0.045, 0.5 * post_h, 0.045),
        DARK_WOOD,
    );
    bx(
        scene,
        meshes,
        head,
        post_q,
        DVec3::new(0.085, 0.11, 0.085),
        IRON,
    );
}

pub(crate) fn draw_belt(scene: &mut Scene, meshes: &DemoMeshes, b: &MechBeltView) {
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
    let mat = if b.slipping { BELT_SLIP_MAT } else { LEATHER };
    for s in [-1.0, 1.0] {
        let a = b.a_pos + perp * (s * b.a_radius * 0.93);
        let b_pt = b.b_pos + perp * (s * b.b_radius * 0.93);
        let seg = b_pt - a;
        let len = seg.length();
        if len < 1e-4 {
            continue;
        }
        let q = frame_rot(seg / len, b.axis);
        bx(
            scene,
            meshes,
            0.5 * (a + b_pt),
            q,
            DVec3::new(0.5 * len, 0.024, 0.006),
            mat,
        );
    }
}
