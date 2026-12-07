//! Mechanical primitives placement, 3D alignment previews, belt/winch linking, and bare-hand
//! cranking/brake interaction (G3.1, ADR-0045). UI window and HUD live in `mech_panel.rs`.

use crate::mech_aim::{MECH_REACH, MechHit, aim_axle, aim_mech, meshes_with};
use crate::mech_view::spin_frame;
use creeer_math::glam::DVec3;
use creeer_net::message::{Command, MechCommand, MechSpec};
use creeer_render::{Camera, DebugLines};
use creeer_server::client::Connection;
use std::f64::consts::TAU;

/// Active mechanical placement / linking tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MechTool {
    #[default]
    None,
    Axle,
    Gear,
    Pulley,
    Belt,
    Crank,
    Blades,
    Winch,
    HookRope,
    Cam,
    Saw,
}

impl MechTool {
    pub(crate) const ALL: [(Self, &'static str); 10] = [
        (Self::Axle, "Bearing & Shaft"),
        (Self::Gear, "Spur Gear"),
        (Self::Pulley, "Pulley"),
        (Self::Belt, "Belt Drive"),
        (Self::Crank, "Hand Crank"),
        (Self::Blades, "Wind Blades"),
        (Self::Winch, "Winch Drum"),
        (Self::HookRope, "Hook Winch Rope"),
        (Self::Cam, "Trip Hammer Cam"),
        (Self::Saw, "Circular Saw"),
    ];

    pub(crate) fn label(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(t, _)| *t == self)
            .map_or("", |(_, s)| *s)
    }
}

/// Client-side state for placing, linking, and cranking mechanical primitives.
#[derive(Debug)]
pub struct MechPlacer {
    pub open: bool,
    pub left_held: bool,
    pub(crate) tool: MechTool,
    pub axle_length: f64,
    pub axle_radius: f64,
    /// 0: Across camera right, 1: Along camera forward, 2: Vertical.
    pub axis_mode: u8,
    pub gear_teeth: u16,
    pub pulley_radius: f64,
    pub belt_tension: f64,
    pub blade_count: u8,
    pub blade_length: f64,
    pub blade_pitch_deg: f64,
    pub winch_radius: f64,
    pub hammer_mass: f64,
    pub saw_radius: f64,
    pub(crate) pending: Option<u32>,
    active_crank: Option<(u32, i8)>,
    pub(crate) queue: Vec<Command>,
    pub(crate) meshes: crate::mech_meshes::MechMeshes,
}

impl Default for MechPlacer {
    fn default() -> Self {
        Self {
            open: false,
            left_held: false,
            tool: MechTool::None,
            axle_length: 1.0,
            axle_radius: 0.05,
            axis_mode: 0,
            gear_teeth: 16,
            pulley_radius: 0.20,
            belt_tension: 350.0,
            blade_count: 4,
            blade_length: 1.6,
            blade_pitch_deg: 22.0,
            winch_radius: 0.12,
            hammer_mass: 15.0,
            saw_radius: 0.25,
            pending: None,
            active_crank: None,
            queue: Vec::new(),
            meshes: crate::mech_meshes::MechMeshes::default(),
        }
    }
}

impl MechPlacer {
    pub fn active(&self) -> bool {
        self.tool != MechTool::None
    }

    pub fn cancel(&mut self) -> bool {
        if self.pending.take().is_some() {
            return true;
        }
        if self.tool != MechTool::None {
            self.tool = MechTool::None;
            return true;
        }
        false
    }

    pub fn wheel(&mut self, notches: f64) -> bool {
        if self.tool != MechTool::Axle || notches.abs() < 0.01 {
            return false;
        }
        let step: i32 = if notches > 0.0 { 1 } else { -1 };
        self.axis_mode =
            u8::try_from((i32::from(self.axis_mode) + step).rem_euclid(3)).unwrap_or(0);
        true
    }

    /// Updates continuous hand-cranking while Left Mouse is held on a `Crank` (bare-handed).
    pub fn update_crank(&mut self, camera: &Camera, c: &Connection, reverse: bool) {
        let want = if self.left_held && !self.active() {
            match aim_mech(camera, c) {
                Some(MechHit::Part { part, .. }) if matches!(part.spec, MechSpec::Crank { .. }) => {
                    Some((part.id, if reverse { -1 } else { 1 }))
                }
                _ => None,
            }
        } else {
            None
        };
        if want != self.active_crank {
            self.active_crank = want;
            let (crank, dir) = want.unwrap_or((0, 0));
            self.queue
                .push(Command::Mech(MechCommand::Crank { crank, dir }));
        }
    }

    /// Handles Left Click in walking mode: mounts/links active primitive, or toggles brake/feather
    /// when clicking a winch/blades bare-handed. Returns `true` if handled.
    pub fn click(&mut self, camera: &Camera, c: &Connection) -> bool {
        if !self.active() {
            if let Some(MechHit::Part { part, .. }) = aim_mech(camera, c) {
                match part.spec {
                    MechSpec::Winch { .. } | MechSpec::Blades { .. } | MechSpec::Axle { .. } => {
                        self.queue
                            .push(Command::Mech(MechCommand::ToggleBrake(part.id)));
                        return true;
                    }
                    MechSpec::Crank { .. } => return true,
                    _ => {}
                }
            }
            return false;
        }
        match self.tool {
            MechTool::None => false,
            MechTool::Axle => {
                if let Some((host, at, axis, _)) = self.axle_preview(camera, c) {
                    self.queue.push(Command::Mech(MechCommand::MountAxle {
                        host,
                        at,
                        axis,
                        radius: self.axle_radius,
                        length: self.axle_length,
                    }));
                }
                true
            }
            MechTool::Belt => {
                if let Some(MechHit::Part { part, .. }) = aim_mech(camera, c)
                    && matches!(part.spec, MechSpec::Pulley { .. })
                {
                    if let Some(a) = self.pending.take() {
                        if a != part.id {
                            self.queue.push(Command::Mech(MechCommand::LinkBelt {
                                a,
                                b: part.id,
                                pretension: self.belt_tension,
                            }));
                        }
                    } else {
                        self.pending = Some(part.id);
                    }
                }
                true
            }
            MechTool::HookRope => {
                if let Some(winch) = self.pending.take() {
                    let target = c
                        .aim(camera.position, camera.forward(), MECH_REACH)
                        .and_then(|a| a.body);
                    self.queue
                        .push(Command::Mech(MechCommand::HookWinch { winch, target }));
                } else if let Some(MechHit::Part { part, .. }) = aim_mech(camera, c)
                    && matches!(part.spec, MechSpec::Winch { .. })
                {
                    if part.hooked.is_some() {
                        self.queue.push(Command::Mech(MechCommand::HookWinch {
                            winch: part.id,
                            target: None,
                        }));
                    } else {
                        self.pending = Some(part.id);
                    }
                }
                true
            }
            other => {
                if let Some((axle, along)) = aim_axle(camera, c)
                    && let Some(spec) = self.attachment_spec(other)
                {
                    self.queue.push(Command::Mech(MechCommand::Attach {
                        axle: axle.id,
                        spec,
                        along,
                    }));
                }
                true
            }
        }
    }

    /// Removes an aimed mechanical part or belt (`U`). Returns `true` if handled.
    pub fn remove_aimed(&mut self, camera: &Camera, c: &Connection) -> bool {
        let Some(hit) = aim_mech(camera, c) else {
            return false;
        };
        let (id, is_belt) = match hit {
            MechHit::Part { part, .. } => (part.id, false),
            MechHit::Belt { belt, .. } => (belt.id, true),
        };
        self.queue
            .push(Command::Mech(MechCommand::Remove { id, is_belt }));
        true
    }

    fn attachment_spec(&self, tool: MechTool) -> Option<MechSpec> {
        Some(match tool {
            MechTool::Gear => MechSpec::Gear {
                radius: f64::from(self.gear_teeth) * 0.01,
                teeth: self.gear_teeth,
            },
            MechTool::Pulley => MechSpec::Pulley {
                radius: self.pulley_radius,
            },
            MechTool::Crank => MechSpec::Crank { arm_radius: 0.30 },
            MechTool::Blades => MechSpec::Blades {
                count: self.blade_count,
                length: self.blade_length,
                chord: 0.30,
                pitch: self.blade_pitch_deg.to_radians(),
            },
            MechTool::Winch => MechSpec::Winch {
                radius: self.winch_radius,
                max_rope: 8.0,
            },
            MechTool::Cam => MechSpec::Cam {
                lift: 0.35,
                hammer_mass: self.hammer_mass,
                arm_len: 0.75,
            },
            MechTool::Saw => MechSpec::Saw {
                radius: self.saw_radius,
            },
            _ => return None,
        })
    }

    fn axle_preview(
        &self,
        camera: &Camera,
        c: &Connection,
    ) -> Option<(
        Option<creeer_net::entity::EntityId>,
        DVec3,
        DVec3,
        Option<DVec3>,
    )> {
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
                        | MechSpec::Saw { radius } => radius,
                        MechSpec::Crank { arm_radius } => arm_radius,
                        MechSpec::Blades { length, .. } => length,
                        MechSpec::Cam { .. } => 0.18,
                        MechSpec::Axle { radius, .. } => radius,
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
