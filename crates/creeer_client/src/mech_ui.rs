//! Mechanical primitives placement, 3D alignment previews, belt/winch linking, and bare-hand
//! cranking/brake interaction (G3.1, ADR-0045). UI window and HUD live in `mech_panel.rs`.

use crate::mech_aim::{MECH_REACH, MechHit, aim_axle, aim_mech};
use creeer_net::entity::{EntityId, Kind};
use creeer_net::message::{Command, MechCommand, MechSpec};
use creeer_render::Camera;
use creeer_server::client::Connection;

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
    /// A loose solid gear picked for measured mounting (Gear tool, first
    /// click): the next axle click mounts it by measurement.
    pub(crate) pending_solid: Option<EntityId>,
    pub(crate) active_crank: Option<(u32, i8)>,
    pub(crate) queue: Vec<Command>,
    pub(crate) meshes: crate::mech_meshes::MechMeshes,
    pub wheel: crate::action_wheel::ActionWheel,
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
            pending_solid: None,
            active_crank: None,
            queue: Vec::new(),
            meshes: crate::mech_meshes::MechMeshes::default(),
            wheel: crate::action_wheel::ActionWheel::default(),
        }
    }
}

impl MechPlacer {
    pub fn active(&self) -> bool {
        self.tool != MechTool::None
    }

    pub fn cancel(&mut self) -> bool {
        if self.pending.take().is_some() || self.pending_solid.take().is_some() {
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

    /// Ends hand-cranking now (focus lost, a mode toggle, an overlay opened):
    /// the button is let go and, if a crank was turning, its stop is queued.
    pub fn stop_crank(&mut self) {
        self.left_held = false;
        if self.active_crank.take().is_some() {
            self.queue
                .push(Command::Mech(MechCommand::Crank { crank: 0, dir: 0 }));
        }
    }

    /// Handles Left Click in walking mode: mounts/links active primitive, or toggles brake/feather
    /// when clicking a winch/blades bare-handed. Returns `true` if handled.
    pub fn click(&mut self, camera: &Camera, c: &Connection) -> bool {
        // B1: while the Tab wheel is open a click only chooses from it; it
        // never also brakes, mounts or links at the crosshair.
        if self.wheel.open {
            return true;
        }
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
                // Measured gear mounting (existing mount interaction, two
                // clicks): with the Gear tool, first click a loose solid
                // gear to pick it up, then click a shaft to mount it — the
                // server measures its cells and fits its bore. With nothing
                // picked, the Gear tool keeps its kit behaviour (creative
                // and test spawners only).
                if other == MechTool::Gear {
                    if let Some(solid) = self.pending_solid {
                        if let Some((axle, along)) = aim_axle(camera, c) {
                            self.queue
                                .push(Command::Mech(MechCommand::MountMeasuredGear {
                                    axle: axle.id,
                                    solid,
                                    along,
                                }));
                            self.pending_solid = None;
                        }
                        return true;
                    }
                    if let Some(entity) = c
                        .aim(camera.position, camera.forward(), MECH_REACH)
                        .and_then(|a| a.body)
                        && matches!(c.kinds.get(&entity), Some(Kind::Solid(_)))
                    {
                        self.pending_solid = Some(entity);
                        return true;
                    }
                }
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

    pub(crate) fn attachment_spec(&self, tool: MechTool) -> Option<MechSpec> {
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
                // The palette's stock hammer head is the catalogue hardened
                // tool steel (mount-time data, GS-13): the row is named on
                // the spec, and the server resolves its law from the packs.
                head_material: "steel_hardened".into(),
            },
            MechTool::Saw => MechSpec::Saw {
                radius: self.saw_radius,
                // A standard full-kerf 254 mm steel blade: 2.2 mm plate, ~3.2 mm tooth set.
                kerf: 0.0032,
                // Fine-tooth blade at the sizing reference pitch (8 mm) in
                // the catalogue hardened tool steel, named at mount (GS-13).
                pitch: 0.008,
                head_material: "steel_hardened".into(),
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
#[path = "mech_ui_tests.rs"]
mod tests;
