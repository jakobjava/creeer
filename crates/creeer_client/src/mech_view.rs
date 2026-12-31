//! 3D rendering of composable mechanical primitives, extruded solid gears/pulleys/saws/cams,
//! solid leather belts, and winch ropes (G3.1, ADR-0045).

use crate::demo::DemoMeshes;
use crate::mech_meshes::MechMeshes;
use crate::mech_view_parts::{draw_belt, draw_blades, draw_cam, draw_pitman, draw_winch};
use crate::physics_view::add_box;
use creeer_math::glam::{DMat3, DQuat, DVec3, Vec3};
use creeer_math::{Frame64, det};
use creeer_net::entity::EntityId;
use creeer_net::interp::Pose;
use creeer_net::message::{MechPartView, MechSpec};
use creeer_render::{DebugLines, Instance, Material, MeshArena, MeshId, Scene};
use creeer_server::client::Connection;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

pub(crate) const IRON: Material = Material::metal([0.34, 0.36, 0.38], 0.44);
pub(crate) const STEEL: Material = Material::metal([0.76, 0.78, 0.81], 0.28);
pub(crate) const TIMBER: Material = Material::dielectric([0.74, 0.56, 0.33], 0.76);
pub(crate) const DARK_WOOD: Material = Material::dielectric([0.46, 0.31, 0.17], 0.80);
pub(crate) const SAIL: Material = Material::dielectric([0.92, 0.89, 0.81], 0.86);
pub(crate) const ROPE: Material = Material::dielectric([0.66, 0.54, 0.34], 0.90);
pub(crate) const LEATHER: Material = Material::dielectric([0.28, 0.19, 0.12], 0.78);
pub(crate) const BELT_SLIP_MAT: Material = Material::dielectric([0.95, 0.42, 0.10], 0.45);
pub(crate) const BRAKE_RED: Material = Material::dielectric([0.78, 0.24, 0.18], 0.62);

pub(crate) const ROPE_LINE: [f32; 4] = [0.76, 0.63, 0.38, 1.0];
pub(crate) const ROPE_TAUT: [f32; 4] = [0.95, 0.82, 0.45, 1.0];

/// Draws a unit-diameter (`radius = 0.5`) `DemoMeshes::cylinder` scaled to physical `(radius, length)`.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn cyl(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    c: DVec3,
    q: DQuat,
    radius: f64,
    length: f64,
    material: Material,
) {
    let diam = (2.0 * radius) as f32;
    scene.add(
        meshes.cylinder,
        Instance {
            frame: Frame64::new(c, q),
            scale: Vec3::new(diam, length as f32, diam),
            material,
            heat: None,
        },
    );
}

pub(crate) fn solid(scene: &mut Scene, mesh: MeshId, c: DVec3, q: DQuat, material: Material) {
    scene.add(
        mesh,
        Instance {
            frame: Frame64::new(c, q),
            scale: Vec3::ONE,
            material,
            heat: None,
        },
    );
}

pub(crate) fn bx(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    c: DVec3,
    q: DQuat,
    half: DVec3,
    mat: Material,
) {
    add_box(scene, meshes, DVec3::ZERO, (c, q, half), mat, None);
}

/// Builds a right-handed orthonormal basis `(u, v, axis)` (`u × v = +axis`) spun by `angle` (rad).
pub(crate) fn spin_frame(axis: DVec3, angle: f64) -> (DVec3, DVec3, DVec3) {
    let w = axis.normalize_or(DVec3::X);
    let ref_v = if w.y.abs() < 0.9 { DVec3::Y } else { DVec3::Z };
    let u0 = ref_v.cross(w).normalize();
    let v0 = w.cross(u0);
    let (s, c) = det::sin_cos(angle);
    (u0 * c + v0 * s, -u0 * s + v0 * c, w)
}

/// Guaranteed right-handed (`det = +1`) rotation aligning local `+X` with `x` and local `+Y` with `y`.
pub(crate) fn frame_rot(x: DVec3, y: DVec3) -> DQuat {
    let x = x.normalize_or(DVec3::X);
    let y = (y - x * y.dot(x))
        .try_normalize()
        .unwrap_or_else(|| x.any_orthonormal_vector());
    let z = x.cross(y);
    DQuat::from_mat3(&DMat3::from_cols(x, y, z)).normalize()
}

/// Right-handed rotation aligning local `+Y` with `axis` and local `+X` with `u`.
pub(crate) fn cyl_rot(u: DVec3, axis: DVec3) -> DQuat {
    let y = axis.normalize_or(DVec3::Y);
    let x = (u - y * u.dot(y))
        .try_normalize()
        .unwrap_or_else(|| y.any_orthonormal_vector());
    frame_rot(x, y)
}

/// Draws every mechanical primitive, belt, and winch rope replicated in `c`.
pub(crate) fn draw(
    scene: &mut Scene,
    lines: &mut DebugLines,
    meshes: &DemoMeshes,
    mech_meshes: &mut MechMeshes,
    arena: &mut MeshArena,
    c: &Connection,
) {
    if c.mech.parts.is_empty() && c.mech.belts.is_empty() {
        return;
    }
    let dt_since = c
        .mech_at
        .map_or(0.0, |t| t.elapsed().as_secs_f64().min(0.15));
    let poses = c.poses_shared();
    // Extrapolated place: a spin angle wraps; a slider's `angle` is a
    // translation (m) and must not.
    let extrapolated = |p: &MechPartView| {
        if matches!(p.spec, MechSpec::Slider { .. }) {
            p.angle + p.speed * dt_since
        } else {
            (p.angle + p.speed * dt_since).rem_euclid(TAU)
        }
    };
    let paired_slider: std::collections::BTreeSet<u32> =
        c.mech.pitmans.iter().map(|w| w.slider).collect();
    // Entities whose solid cells this client holds: a measured gear among
    // them is drawn from its cells by `solid_view` at its driven pose, so
    // the analytic contour must not be drawn over it (LAWS 4).
    let solid_ids: std::collections::BTreeSet<u32> = c
        .kinds
        .iter()
        .filter(|(_, k)| matches!(k, creeer_net::entity::Kind::Solid(_)))
        .map(|(&id, _)| id.0)
        .collect();
    for p in &c.mech.parts {
        // A paired slider's eye is drawn by its pitman (below, from the pin).
        if paired_slider.contains(&p.id) {
            continue;
        }
        if let Some(w) = c.mech.pitmans.iter().find(|w| w.pin == p.id)
            && let Some(slider) = c.mech.parts.iter().find(|x| x.id == w.slider)
        {
            draw_pitman(
                scene,
                meshes,
                p,
                extrapolated(p),
                slider,
                extrapolated(slider),
            );
            continue;
        }
        draw_part(
            scene,
            lines,
            meshes,
            mech_meshes,
            arena,
            p,
            extrapolated(p),
            None,
            &poses,
            &solid_ids,
        );
    }
    for b in &c.mech.belts {
        draw_belt(scene, meshes, b);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_part(
    scene: &mut Scene,
    lines: &mut DebugLines,
    meshes: &DemoMeshes,
    mech_meshes: &mut MechMeshes,
    arena: &mut MeshArena,
    p: &MechPartView,
    angle: f64,
    custom: Option<MeshId>,
    poses: &BTreeMap<EntityId, Pose>,
    solid_ids: &std::collections::BTreeSet<u32>,
) {
    // A measured gear whose cells this client holds is drawn from those
    // cells (`solid_view`, driven pose); the analytic contour would lie
    // about its teeth. Without the cells yet, fall back to the contour at
    // the measured numbers until the solid arrives.
    if crate::mech_meshes::gear_drawn_from_cells(p, solid_ids) {
        return;
    }
    let (u, _, w) = spin_frame(p.axis, angle);
    let q = cyl_rot(u, w);
    match p.spec {
        MechSpec::Axle { radius, length } => draw_axle(scene, meshes, p, q, u, w, radius, length),
        MechSpec::Gear { radius, teeth } => {
            let gear_mesh = custom.unwrap_or_else(|| mech_meshes.gear(arena, radius, teeth));
            solid(scene, gear_mesh, p.pos, q, TIMBER);
            let hub_r = (radius * 0.34).clamp(0.045, 0.11);
            cyl(scene, meshes, p.pos, q, hub_r, 0.068, DARK_WOOD);
            cyl(scene, meshes, p.pos, q, hub_r * 0.65, 0.082, IRON);
            let spoke_len = (radius * 0.72).max(0.05);
            bx(
                scene,
                meshes,
                p.pos,
                q,
                DVec3::new(spoke_len, 0.030, 0.012),
                DARK_WOOD,
            );
        }
        MechSpec::Pulley { radius } => {
            let pulley_mesh = custom.unwrap_or_else(|| mech_meshes.pulley(arena, radius));
            solid(scene, pulley_mesh, p.pos, q, TIMBER);
            let hub_r = (radius * 0.28).clamp(0.035, 0.08);
            cyl(scene, meshes, p.pos, q, hub_r, 0.09, IRON);
            bx(
                scene,
                meshes,
                p.pos,
                q,
                DVec3::new(radius * 0.72, 0.038, 0.014),
                DARK_WOOD,
            );
        }
        MechSpec::Crank { arm_radius } => draw_crank(scene, meshes, p, q, u, w, arm_radius),
        MechSpec::Blades {
            count,
            length,
            chord,
            pitch,
        } => draw_blades(scene, meshes, p, q, w, angle, count, length, chord, pitch),
        MechSpec::Winch { radius, max_rope } => {
            draw_winch(scene, lines, meshes, p, q, w, radius, max_rope, poses);
        }
        MechSpec::Cam { lift, arm_len, .. } => {
            draw_cam(
                scene,
                meshes,
                mech_meshes,
                arena,
                p,
                angle,
                w,
                lift,
                arm_len,
                custom,
            );
        }
        MechSpec::Saw { radius, .. } => {
            let saw_mesh = mech_meshes.saw(arena, radius);
            solid(scene, saw_mesh, p.pos, q, STEEL);
            cyl(
                scene,
                meshes,
                p.pos,
                q,
                (radius * 0.24).max(0.04),
                0.034,
                IRON,
            );
        }
        // An unpaired crank pin (no frame in datum reach): web and pin
        // spinning with the shaft, drawn from the replicated angle.
        MechSpec::CrankPin { offset } => {
            bx(
                scene,
                meshes,
                p.pos + u * (0.5 * offset),
                q,
                DVec3::new(0.5 * offset, 0.02, 0.026),
                IRON,
            );
            cyl(
                scene,
                meshes,
                p.pos + u * offset + w * 0.05,
                q,
                0.024,
                0.22,
                STEEL,
            );
        }
        // An unpaired slider: its guide shoe at the datum point and the pin
        // eye at datum + guide·u (`angle` here is the translation).
        MechSpec::Slider { .. } => {
            bx(
                scene,
                meshes,
                p.pos,
                q,
                DVec3::new(0.09, 0.05, 0.09),
                DARK_WOOD,
            );
            cyl(scene, meshes, p.pos + w * angle, q, 0.05, 0.12, IRON);
        }
    }
}

/// A shaft thinner than this goes in a hole made with a brace, its radius (m).
const BORED: f64 = 0.02;

#[allow(clippy::too_many_arguments)]
fn draw_axle(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    p: &MechPartView,
    q: DQuat,
    u: DVec3,
    w: DVec3,
    radius: f64,
    length: f64,
) {
    cyl(scene, meshes, p.pos, q, radius, length, TIMBER);
    // (A thin one turns in a hole bored in what holds it: no housings and no key on it, through
    // which a cog put on it went, ADR-0166.)
    if radius < BORED {
        return;
    }
    bx(
        scene,
        meshes,
        p.pos + u * (radius * 0.94),
        q,
        DVec3::new(0.010, 0.44 * length, 0.012),
        IRON,
    );
    let up = p.pos.normalize_or(DVec3::Y);
    let side = up
        .cross(w)
        .try_normalize()
        .unwrap_or_else(|| w.any_orthonormal_vector());
    let bq = cyl_rot(side, w);
    let b_up = w.cross(side).normalize_or(up);
    let pad = (0.5 * length - 0.065).max(0.0);
    let housing_mat = if p.brake { BRAKE_RED } else { IRON };
    for end in [-pad, pad] {
        let bc = p.pos + w * end;
        cyl(scene, meshes, bc, bq, radius * 1.38, 0.085, housing_mat);
        bx(
            scene,
            meshes,
            bc - b_up * (radius * 0.95),
            bq,
            DVec3::new(radius * 1.95, 0.044, radius * 0.65),
            housing_mat,
        );
    }
}

fn draw_crank(
    scene: &mut Scene,
    meshes: &DemoMeshes,
    p: &MechPartView,
    q: DQuat,
    u: DVec3,
    w: DVec3,
    arm_radius: f64,
) {
    cyl(scene, meshes, p.pos, q, 0.065, 0.068, IRON);
    bx(
        scene,
        meshes,
        p.pos + u * (0.5 * arm_radius),
        q,
        DVec3::new(0.5 * arm_radius, 0.018, 0.024),
        IRON,
    );
    let handle_dir = -w;
    cyl(
        scene,
        meshes,
        p.pos + u * arm_radius + handle_dir * 0.085,
        q,
        0.022,
        0.16,
        TIMBER,
    );
    cyl(
        scene,
        meshes,
        p.pos + u * arm_radius + handle_dir * 0.165,
        q,
        0.028,
        0.016,
        IRON,
    );
}
#[cfg(test)]
#[path = "mech_view_tests.rs"]
mod tests;
