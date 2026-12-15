//! Part-specific 3D drawing helpers for mechanical primitives (blades, winches, cams, belts).

use crate::demo::DemoMeshes;
use crate::mech_meshes::MechMeshes;
use crate::mech_view::{
    BELT_SLIP_MAT, BRAKE_RED, DARK_WOOD, IRON, LEATHER, ROPE, ROPE_LINE, ROPE_TAUT, SAIL, STEEL,
    TIMBER, bx, cyl, cyl_rot, frame_rot, solid, spin_frame,
};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use creeer_net::message::{MechBeltView, MechPartView, MechSpec};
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
    max_rope: f64,
    poses: &BTreeMap<EntityId, Pose>,
) {
    let width = 0.30;
    let barrel_r = radius * 0.80;
    // Bare wooden drum barrel + end flanges (red when ratchet brake is engaged).
    cyl(scene, meshes, p.pos, q, barrel_r, width, DARK_WOOD);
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
    // Visible coiled rope turns growing/shrinking across the barrel as rope winds/unwinds.
    let wound = (max_rope - p.rope_out).clamp(0.0, max_rope);
    let circ = (TAU * radius).max(0.1);
    let turns = (wound / circ).clamp(0.0, 24.0);
    let rope_d = 0.022;
    let max_per_layer = ((width - 0.03) / rope_d).floor().max(1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole_coils = turns.ceil().min(max_per_layer * 2.0) as usize;
    let usable = width - 0.036;
    let mut last_axial = -0.5 * usable;
    let mut outer_r = barrel_r + 0.5 * rope_d;
    for k in 0..whole_coils {
        #[allow(clippy::cast_precision_loss)]
        let kf = k as f64;
        let layer = (kf / max_per_layer).floor();
        let slot = kf - layer * max_per_layer;
        let axial = -0.5 * usable + (slot + 0.5) * rope_d;
        let coil_r = barrel_r + (layer + 0.65) * rope_d;
        cyl(
            scene,
            meshes,
            p.pos + w * axial,
            q,
            coil_r,
            rope_d * 0.88,
            ROPE,
        );
        last_axial = axial;
        outer_r = coil_r;
    }
    let up = p.pos.normalize_or(DVec3::Y);
    let side = up
        .cross(w)
        .try_normalize()
        .unwrap_or_else(|| w.any_orthonormal_vector());
    let anchor = p.pos + w * last_axial + side * outer_r;
    let end = p
        .hooked
        .and_then(|id| poses.get(&id).map(|pose| pose.position))
        .unwrap_or_else(|| anchor - up * p.rope_out.min(4.0));
    lines.line(
        anchor,
        end,
        if p.tension > 20.0 {
            ROPE_TAUT
        } else {
            ROPE_LINE
        },
    );
    let dir = end - anchor;
    let len = dir.length();
    if len > 0.05 {
        let rq = cyl_rot(dir.any_orthonormal_vector(), dir / len);
        cyl(scene, meshes, 0.5 * (anchor + end), rq, 0.011, len, ROPE);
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
    custom: Option<creeer_render::MeshId>,
) {
    let up = p.pos.normalize_or(DVec3::Y);
    let side = up
        .cross(w)
        .try_normalize()
        .unwrap_or_else(|| w.any_orthonormal_vector());
    let (s, c) = det::sin_cos(angle);
    let lobe_u = (side * c + w.cross(side) * s).normalize();
    let cam_q = cyl_rot(lobe_u, w);
    let cam_mesh = custom.unwrap_or_else(|| mech_meshes.cam(arena, lift));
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

/// The two pin points a pitman joins (m, world): the crank pin at shaft
/// angle `pin_angle` (θ from the guide axis at top dead centre, the solver's
/// convention: pin = centre + r·(cosθ·s + sinθ·(a×s)) with `a` the shaft axis
/// and `s` the guide axis in the pin plane) and the slider pin at datum +
/// guide·`slider_u`. Pure geometry, shared by the draw and its test: at any
/// solved state the distance between the points is the pitman datum length.
pub(crate) fn pitman_points(
    pin: &MechPartView,
    pin_angle: f64,
    slider: &MechPartView,
    slider_u: f64,
) -> (DVec3, DVec3) {
    let offset = match pin.spec {
        MechSpec::CrankPin { offset } => offset,
        _ => 0.0,
    };
    let a = pin.axis.normalize_or(DVec3::Z);
    let s_raw = slider.axis.normalize_or(DVec3::Y);
    // The guide direction in the pin plane (the solver's axis is this line).
    let s = (s_raw - a * s_raw.dot(a)).try_normalize().unwrap_or(s_raw);
    let t = a
        .cross(s)
        .try_normalize()
        .unwrap_or_else(|| a.any_orthonormal_vector());
    let (sin, cos) = det::sin_cos(pin_angle);
    let p = pin.pos + (s * cos + t * sin) * offset;
    let q = slider.pos + s_raw * slider_u;
    (p, q)
}

/// Draws a pitman timber pin-to-pin between a crank pin and its slider eye,
/// with the crank web and both pin eyes (what is drawn is what the
/// crank-slider constraint solves, LAWS 4).
pub(crate) fn draw_pitman(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    pin: &MechPartView,
    pin_angle: f64,
    slider: &MechPartView,
    slider_u: f64,
) {
    let (p, q) = pitman_points(pin, pin_angle, slider, slider_u);
    let a = pin.axis.normalize_or(DVec3::Z);
    let s = slider.axis.normalize_or(DVec3::Y);
    // Crank web: shaft centre to pin point.
    let web = p - pin.pos;
    if web.length_squared() > 1e-9 {
        let dir = web.normalize();
        cyl(
            scene,
            meshes,
            pin.pos + web * 0.5,
            cyl_rot(a, dir),
            0.028,
            web.length(),
            IRON,
        );
    }
    // The pin itself, along the shaft at the pin point.
    cyl(
        scene,
        meshes,
        p + a * 0.05,
        cyl_rot(s, a),
        0.024,
        0.22,
        STEEL,
    );
    // The slider eye the pitman's far end rides on.
    cyl(scene, meshes, q, cyl_rot(s, a), 0.05, 0.12, DARK_WOOD);
    // The pitman bar, pin to pin.
    let bar = q - p;
    if bar.length_squared() > 1e-9 {
        cyl(
            scene,
            meshes,
            p + bar * 0.5,
            cyl_rot(a, bar.normalize()),
            0.034,
            bar.length(),
            TIMBER,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(id: u32, spec: MechSpec, pos: DVec3, axis: DVec3) -> MechPartView {
        MechPartView {
            id,
            spec,
            axle: Some(1),
            pos,
            axis,
            angle: 0.0,
            speed: 0.0,
            torque: 0.0,
            brake: false,
            rope_out: 0.0,
            hooked: None,
            tension: 0.0,
            cam_lift: 0.0,
            measured_solid: None,
        }
    }

    /// The drawn pitman is the solved pitman (LAWS 4): at any crank angle,
    /// pin point to slider eye (slider at its derived translation
    /// u = x(θ) − L) measures exactly the pitman datum length.
    #[test]
    fn pitman_points_join_at_the_datum_length() {
        let (r, l) = (0.22, 1.2);
        let pin = view(
            2,
            MechSpec::CrankPin { offset: r },
            DVec3::new(0.0, 0.0, 0.2),
            DVec3::Z,
        );
        let slider = view(
            3,
            MechSpec::Slider {
                mass: 45.0,
                pitman_len: l,
            },
            DVec3::new(0.0, l, 0.2),
            DVec3::Y,
        );
        for theta in [0.0, 0.9, std::f64::consts::PI / 2.0, 2.4, TAU - 0.3] {
            let (s, c) = det::sin_cos(theta);
            let u = r * c + (l * l - r * r * s * s).sqrt() - l;
            let (p, q) = pitman_points(&pin, theta, &slider, u);
            let len = (q - p).length();
            assert!(
                (len - l).abs() < 1e-9,
                "theta {theta}: pin-to-pin {len} against datum {l}"
            );
        }
    }
}
