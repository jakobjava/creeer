//! Toolbar and sheet-tab bar widgets for the 2D white-paper drafting pad (ADR-0044).

use super::DraftPad;
use super::tools::{DraftTool, PRESETS};
use creeer_building::draft::{Folio, Sheet, SheetPlane};
use creeer_ui::egui;

impl DraftPad {
    pub(super) fn top_folio_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Folio:");
            ui.add(egui::TextEdit::singleline(&mut self.folio.name).desired_width(140.0));
            if ui.button("Save").clicked() {
                self.save_folio();
            }
            egui::ComboBox::from_id_salt("load_folio")
                .selected_text("Load...")
                .width(110.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(false, "Starter: Footbridge").clicked() {
                        self.push_undo();
                        self.folio = Folio::starter_footbridge();
                        self.active_sheet = 0;
                        self.selected = None;
                        self.status = Some("Loaded starter Footbridge".into());
                    }
                    for name in self.saved_names.clone() {
                        if ui.selectable_label(false, &name).clicked() {
                            self.load_folio(&name);
                        }
                    }
                });
            if ui.button("New Blank").clicked() {
                self.push_undo();
                self.folio = Folio::blank("Untitled");
                self.active_sheet = 0;
                self.selected = None;
                self.drag_start = None;
            }
            ui.separator();
            if ui.button("Stake on Site").clicked() {
                self.request_stake = true;
                self.open = false;
            }
            if ui.button("Clear Stake").clicked() {
                self.request_clear_stake = true;
            }
            if let Some(msg) = &self.status {
                ui.separator();
                ui.label(msg);
            }
        });
    }

    pub(super) fn sheet_tabs_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.folio.sheets.len() {
                let label = format!(
                    "{} ({:+.2}m)",
                    self.folio.sheets[i].name, self.folio.sheets[i].offset
                );
                if ui.selectable_label(self.active_sheet == i, label).clicked() {
                    self.active_sheet = i;
                    self.selected = None;
                    self.drag_start = None;
                }
            }
            if ui.button("+ Sheet").clicked() {
                self.push_undo();
                let n = self.folio.sheets.len() + 1;
                self.folio
                    .sheets
                    .push(Sheet::new(format!("Sheet {n}"), SheetPlane::Side, 0.0));
                self.active_sheet = self.folio.sheets.len() - 1;
            }
            if ui.button("Duplicate").clicked() {
                self.push_undo();
                let mut copy = self.folio.sheets[self.active_sheet].clone();
                copy.name = format!("{} copy", copy.name);
                copy.offset += 0.9;
                self.folio.sheets.push(copy);
                self.active_sheet = self.folio.sheets.len() - 1;
            }
            if self.folio.sheets.len() > 1 && ui.button("Remove Sheet").clicked() {
                self.push_undo();
                self.folio.sheets.remove(self.active_sheet);
                self.clamp_sheet();
                self.selected = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            let sheet = &mut self.folio.sheets[self.active_sheet];
            ui.label("Sheet:");
            ui.add(egui::TextEdit::singleline(&mut sheet.name).desired_width(120.0));
            egui::ComboBox::from_id_salt("sheet_plane")
                .selected_text(sheet.plane.label())
                .show_ui(ui, |ui| {
                    for plane in [SheetPlane::Side, SheetPlane::Front, SheetPlane::Top] {
                        ui.selectable_value(&mut sheet.plane, plane, plane.label());
                    }
                });
            let (_, _, off_label) = sheet.plane.axes_labels();
            ui.label(format!("{off_label}:"));
            ui.add(
                egui::DragValue::new(&mut sheet.offset)
                    .speed(0.05)
                    .fixed_decimals(3),
            );
            if ui.button("Mirror Horizontal").clicked() {
                self.push_undo();
                self.folio.sheets[self.active_sheet].mirror_u(0.0);
            }
        });
    }

    pub(super) fn tool_and_snap_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (tool, label) in [
                (DraftTool::Member, "Member"),
                (DraftTool::Line, "Pencil Line"),
                (DraftTool::Circle, "Pencil Circle"),
                (DraftTool::Select, "Select"),
            ] {
                if ui.selectable_label(self.tool == tool, label).clicked() {
                    self.tool = tool;
                    self.drag_start = None;
                }
            }
            if self.tool == DraftTool::Member {
                let p = PRESETS[self.preset.min(PRESETS.len() - 1)];
                egui::ComboBox::from_id_salt("part_preset")
                    .selected_text(p.name)
                    .width(105.0)
                    .show_ui(ui, |ui| {
                        for (i, pr) in PRESETS.iter().enumerate() {
                            if ui.selectable_label(self.preset == i, pr.name).clicked() {
                                self.preset = i;
                                self.on_edge = pr.default_edge;
                            }
                        }
                    });
                let orient = if self.on_edge { "On edge" } else { "Flat" };
                if ui.button(orient).clicked() {
                    self.on_edge = !self.on_edge;
                }
            }
            ui.separator();
            ui.label("Length (m):");
            ui.add(
                egui::TextEdit::singleline(&mut self.typed_len)
                    .hint_text("auto")
                    .desired_width(48.0),
            );
            ui.separator();
            let grid_label = if self.snap.grid_step <= 0.0 {
                "Grid: Off".to_owned()
            } else {
                format!("Grid: {:.2}m", self.snap.grid_step)
            };
            egui::ComboBox::from_id_salt("grid_snap")
                .selected_text(grid_label)
                .width(88.0)
                .show_ui(ui, |ui| {
                    for (val, txt) in [
                        (0.10, "0.10 m"),
                        (0.05, "0.05 m"),
                        (0.01, "0.01 m"),
                        (0.0, "Off"),
                    ] {
                        ui.selectable_value(&mut self.snap.grid_step, val, txt);
                    }
                });
            ui.checkbox(&mut self.snap.endpoints, "Pts");
            ui.checkbox(&mut self.snap.angles, "15°");
            ui.checkbox(&mut self.snap.cross_refs, "Refs");
            ui.separator();
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                .clicked()
            {
                self.do_undo();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("Redo"))
                .clicked()
            {
                self.do_redo();
            }
            if ui
                .add_enabled(self.selected.is_some(), egui::Button::new("Delete"))
                .clicked()
            {
                self.delete_selected();
            }
            if ui.button("Reset View").clicked() {
                self.pan = [0.0, 0.5];
                self.zoom = 180.0;
            }
        });
    }
}
