//! 3D shaft placement snapping and gear-mesh alignment preview for `MechPlacer` (`mech_ui.rs`).

use crate::mech_aim::{MECH_REACH, aim_axle, meshes_with};
use crate::mech_ui::{MechPlacer, MechTool};
use crate::mech_view::spin_frame;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::MechSpec;
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;
use std::f64::consts::TAU;

impl MechPlacer {
    pub(crate) fn axle_preview(
        &self,
        camera: &Camera,
        c: &Connection,
    ) -> Option<(Option<EntityId>, DVec3, DVec3, Option<DVec3>)> {
        let hit = c.aim(camera.position, camera.forward(), MECH_REACH)?;
        let up = hit.point.normalize_or(DVec3::Y);
        let fwd = camera.forward().reject_from(up).normalize_or(DVec3::Z);
        let right = fwd.cross(up).normalize_or(DVec3::X);
        let mut axis = match self.axis_mode {
            0 => right,
            1 => fwd,
            _ => up,
        };
        let mut at = hit.point + up * (self.axle_radius + 0.05);
        // Snap parallel at exact gear-mesh pitch distance when aiming near an existing gear.
        let mut snap_from = None;
        let cand_r = f64::from(self.gear_teeth) * 0.01;
        let mut best_d = 0.75;
        for g in &c.mech.parts {
            let MechSpec::Gear { radius: rb, .. } = g.spec else {
                continue;
            };
            let diff = at - g.pos;
            let axial = diff.dot(g.axis);
            let radial_v = diff - g.axis * axial;
            let dist = radial_v.length();
            if axial.abs() <= 0.6 && dist > 0.04 && dist < best_d {
                let dir = radial_v / dist;
                best_d = dist;
                axis = g.axis;
                at = g.pos + dir * (rb + cand_r);
                snap_from = Some(g.pos);
            }
        }
        Some((hit.body, at, axis, snap_from))
    }

    /// Draws 3D chalk/amber placement preview and gear-mesh lock highlight.
    pub fn draw_preview(&self, lines: &mut DebugLines, camera: &Camera, c: &Connection) {
        match self.tool {
            MechTool::None => {}
            MechTool::Axle => {
                if let Some((_, at, axis, snap_from)) = self.axle_preview(camera, c) {
                    let h = 0.5 * self.axle_length;
                    let col = if snap_from.is_some() {
                        [0.32, 0.90, 0.42, 1.0]
                    } else {
                        [0.95, 0.78, 0.25, 1.0]
                    };
                    lines.line(at - axis * h, at + axis * h, col);
                    draw_ring(lines, at, axis, self.axle_radius, col);
                    if let Some(src) = snap_from {
                        lines.line(src, at, col);
                    }
                }
            }
            MechTool::Belt | MechTool::HookRope => {
                if let Some(a_id) = self.pending
                    && let Some(pa) = c.mech.parts.iter().find(|p| p.id == a_id)
                {
                    let end = c
                        .aim(camera.position, camera.forward(), MECH_REACH)
                        .map_or(camera.position + camera.forward() * 2.5, |a| a.point);
                    lines.line(pa.pos, end, [0.95, 0.75, 0.22, 1.0]);
                }
            }
            other => {
                if let Some((axle, along)) = aim_axle(camera, c)
                    && let Some(spec) = self.attachment_spec(other)
                {
                    let pos = axle.pos + axle.axis * along;
                    let r = match spec {
                        MechSpec::Gear { radius, .. }
                        | MechSpec::Pulley { radius }
                        | MechSpec::Winch { radius, .. }
                        | MechSpec::Saw { radius, .. } => radius,
                        MechSpec::Crank { arm_radius } => arm_radius,
                        MechSpec::Blades { length, .. } => length,
                        MechSpec::Cam { .. } => 0.18,
                        MechSpec::Axle { radius, .. } => radius,
                        MechSpec::CrankPin { offset } => offset,
                        MechSpec::Slider { .. } => 0.18,
                    };
                    let meshed = matches!(spec, MechSpec::Gear { .. })
                        && meshes_with(c, axle.id, pos, axle.axis, r).is_some();
                    let col = if meshed {
                        [0.32, 0.90, 0.42, 1.0]
                    } else {
                        [0.95, 0.78, 0.25, 1.0]
                    };
                    draw_ring(lines, pos, axle.axis, r, col);
                    lines.line(pos - axle.axis * 0.12, pos + axle.axis * 0.12, col);
                }
            }
        }
    }
}

fn draw_ring(lines: &mut DebugLines, centre: DVec3, axis: DVec3, radius: f64, col: [f32; 4]) {
    let segs = 24usize;
    let (mut prev, _, _) = spin_frame(axis, 0.0);
    prev = centre + prev * radius;
    for k in 1..=segs {
        #[allow(clippy::cast_precision_loss)]
        let a = TAU * (k as f64) / (segs as f64);
        let (u, _, _) = spin_frame(axis, a);
        let next = centre + u * radius;
        lines.line(prev, next, col);
        prev = next;
    }
}
