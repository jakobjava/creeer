//! Mechanical Parts palette window (`Tab`) and top HUD readout (G3.1, ADR-0045).

use crate::mech_aim::aim_mech;
use crate::mech_ui::{MechPlacer, MechTool};
use creeer_render::Camera;
use creeer_server::client::Connection;
use creeer_ui::egui::{self, RichText};
use creeer_ui::paint::{self, Row};
use creeer_ui::theme::{BODY, HIGHLIGHT, TEXT, TEXT_DIM};

impl MechPlacer {
    /// Right-side Mechanical Parts palette window (`Tab`).
    pub fn window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Mechanical Parts (Tab)")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::RIGHT_TOP, [-16.0, 120.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Bolt bearings onto timber, then mount parts onto shafts.")
                        .color(TEXT_DIM),
                );
                ui.separator();
                for (tool, name) in MechTool::ALL {
                    let picked = self.tool == tool;
                    if ui.selectable_label(picked, name).clicked() {
                        self.tool = if picked { MechTool::None } else { tool };
                        self.pending = None;
                        self.open = false;
                    }
                }
                ui.separator();
                self.params_ui(ui);
                if ui
                    .button("Open Carving Jig (Custom Gear / Cam)...")
                    .clicked()
                {
                    self.carve.open = true;
                    self.open = false;
                }
                if self.active() && ui.button("Clear selection (Right Click)").clicked() {
                    self.tool = MechTool::None;
                    self.pending = None;
                }
            });
        self.open = open;
    }

    fn params_ui(&mut self, ui: &mut egui::Ui) {
        match self.tool {
            MechTool::Axle => {
                ui.horizontal(|ui| {
                    ui.label("Length:");
                    for l in [0.6, 1.0, 1.6, 2.4] {
                        ui.selectable_value(&mut self.axle_length, l, format!("{l:.1} m"));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Axis (Wheel):");
                    for (m, lbl) in [(0, "Across"), (1, "Along"), (2, "Vertical")] {
                        ui.selectable_value(&mut self.axis_mode, m, lbl);
                    }
                });
            }
            MechTool::Gear => {
                ui.horizontal(|ui| {
                    ui.label("Teeth:");
                    for t in [8, 12, 16, 24, 32] {
                        ui.selectable_value(&mut self.gear_teeth, t, format!("{t}T"));
                    }
                });
                ui.small(format!(
                    "Pitch radius {:.0} cm (green ring = meshes with neighbour)",
                    f64::from(self.gear_teeth)
                ));
            }
            MechTool::Pulley => {
                ui.horizontal(|ui| {
                    ui.label("Radius:");
                    for r in [0.12, 0.20, 0.30] {
                        ui.selectable_value(
                            &mut self.pulley_radius,
                            r,
                            format!("{:.0} cm", r * 100.0),
                        );
                    }
                });
            }
            MechTool::Belt => {
                ui.horizontal(|ui| {
                    ui.label("Tension:");
                    for t in [150.0, 350.0, 800.0] {
                        ui.selectable_value(&mut self.belt_tension, t, format!("{t:.0} N"));
                    }
                });
            }
            MechTool::Blades => {
                ui.horizontal(|ui| {
                    ui.label("Blades:");
                    for n in [4, 6] {
                        ui.selectable_value(&mut self.blade_count, n, format!("{n}"));
                    }
                    for l in [1.2, 1.6, 2.2] {
                        ui.selectable_value(&mut self.blade_length, l, format!("{l:.1} m"));
                    }
                });
            }
            MechTool::Winch => {
                ui.horizontal(|ui| {
                    ui.label("Drum:");
                    for r in [0.10, 0.12, 0.18] {
                        ui.selectable_value(
                            &mut self.winch_radius,
                            r,
                            format!("{:.0} cm", r * 100.0),
                        );
                    }
                });
            }
            MechTool::Cam => {
                ui.horizontal(|ui| {
                    ui.label("Hammer:");
                    for m in [12.0, 25.0] {
                        ui.selectable_value(&mut self.hammer_mass, m, format!("{m:.0} kg"));
                    }
                });
            }
            MechTool::Saw => {
                ui.horizontal(|ui| {
                    ui.label("Blade:");
                    for r in [0.22, 0.32] {
                        ui.selectable_value(
                            &mut self.saw_radius,
                            r,
                            format!("{:.0} cm", r * 200.0),
                        );
                    }
                });
            }
            MechTool::None | MechTool::Crank | MechTool::HookRope | MechTool::Carved => {}
        }
    }

    /// Top-center HUD strip showing active mechanical placement mode or crosshair telemetry.
    pub fn draw_hud(&self, ctx: &egui::Context, camera: &Camera, c: &Connection, offset_y: f32) {
        let msg = if self.active() {
            let hint = match self.tool {
                MechTool::Axle => {
                    "Click timber/ground to mount · Wheel: axis · Right Click: cancel"
                }
                MechTool::Belt if self.pending.is_some() => "Click second pulley to connect belt",
                MechTool::Belt => "Click first pulley for belt",
                MechTool::HookRope if self.pending.is_some() => {
                    "Click load (block/crate) to hook rope"
                }
                MechTool::HookRope => "Click winch drum to hook or release rope",
                _ => "Aim at a shaft and click to bolt on · Right Click: cancel",
            };
            let label = if self.tool == MechTool::Carved
                && let Some(cp) = &self.carved_part
            {
                format!("Carved {} (Eff {:.0}%)", cp.name, cp.efficiency * 100.0)
            } else {
                self.tool.label().to_owned()
            };
            Some(format!("{label} — {hint}"))
        } else {
            aim_mech(camera, c).map(crate::mech_aim::describe)
        };
        let Some(text) = msg else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("mech hud"),
        ));
        let row = Row {
            key: Some("Tab"),
            text: &text,
            colour: if self.active() { HIGHLIGHT } else { TEXT },
            size: BODY,
        };
        let rect = ctx.content_rect();
        paint::strip(&painter, egui::pos2(rect.center().x, offset_y), &[row]);
    }
}
