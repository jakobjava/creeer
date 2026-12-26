//! Paper notebook page tabs and quiet bottom-margin ink strip (no CAD window chrome or rows of
//! grey software buttons, ADR-0044).

use super::draw::{GRAPHITE, INK, PAPER_BG, PAPER_EDGE, RED_PENCIL};
use super::tools::{DraftTool, PRESETS};
use super::{DraftPad, Slip};
use creeer_building::draft::{Folio, SheetPlane};
use creeer_building::radial_pattern::RadialPattern;
use creeer_ui::egui::{self, Color32, RichText, Stroke, Vec2};

const TAB_INACTIVE: Color32 = Color32::from_rgb(240, 242, 246);
const SLIP_BG: Color32 = Color32::WHITE;

impl DraftPad {
    /// Physical index tabs peeking above the top edge of the white paper sheet.
    pub(super) fn page_tabs_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for i in 0..self.folio.sheets.len() {
                let active = self.active_sheet == i;
                let bg = if active { PAPER_BG } else { TAB_INACTIVE };
                let fg = if active { INK } else { GRAPHITE };
                let label = format!(" {} ", self.folio.sheets[i].name);
                let btn = egui::Button::new(RichText::new(label).color(fg).size(12.5))
                    .fill(bg)
                    .stroke(Stroke::new(1.0, PAPER_EDGE))
                    .corner_radius(egui::CornerRadius {
                        nw: 4,
                        ne: 4,
                        sw: 0,
                        se: 0,
                    });
                if ui.add(btn).clicked() {
                    self.select_sheet(i);
                }
            }
            let add_btn = egui::Button::new(RichText::new(" + ").color(GRAPHITE).size(12.5))
                .fill(TAB_INACTIVE)
                .stroke(Stroke::new(1.0, PAPER_EDGE))
                .corner_radius(egui::CornerRadius {
                    nw: 4,
                    ne: 4,
                    sw: 0,
                    se: 0,
                });
            if ui.add(add_btn).clicked() {
                self.add_sheet();
            }
        });
    }

    /// Quiet flat ink-on-paper margin strip along the bottom edge of the sheet.
    pub(super) fn bottom_ink_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (tool, name) in [
                (DraftTool::Member, "Pen"),
                (DraftTool::Ring, "Ring"),
                (DraftTool::Carve, "Carve"),
                (DraftTool::Line, "Pencil"),
                (DraftTool::Circle, "Compass"),
                (DraftTool::Select, "Eraser"),
            ] {
                let on = self.tool == tool;
                let txt = if on {
                    RichText::new(name).color(RED_PENCIL).strong().underline()
                } else {
                    RichText::new(name).color(INK)
                };
                if ui.add(egui::Button::new(txt).frame(false)).clicked() {
                    self.select_tool(tool);
                }
            }

            if self.tool == DraftTool::Carve {
                ui.label(RichText::new("|").color(PAPER_EDGE));
                let sym = self.effective_pattern().symmetry;
                if ink_link(ui, "−", GRAPHITE) && sym > 1 {
                    self.with_pattern_edit(|p| p.set_symmetry(sym - 1));
                }
                ui.label(RichText::new(format!("{sym}×")).color(INK));
                if ink_link(ui, "+", GRAPHITE) && sym < 36 {
                    self.with_pattern_edit(|p| p.set_symmetry(sym + 1));
                }
                ui.label(RichText::new("|").color(PAPER_EDGE));
                if ink_link(ui, "Gear", GRAPHITE) {
                    let guide = RadialPattern::gear_guide(sym.clamp(8, 32));
                    self.with_pattern_edit(|p| *p = guide);
                }
                if ink_link(ui, "Cam", GRAPHITE) {
                    self.with_pattern_edit(|p| *p = RadialPattern::cam_guide(0.09, 0.34));
                }
                if ink_link(ui, "Wheel", GRAPHITE) {
                    self.with_pattern_edit(|p| *p = RadialPattern::wheel_guide(0.18));
                }
                if ink_link(ui, "Blank", GRAPHITE) {
                    self.with_pattern_edit(|p| p.sector_points.clear());
                }
                if ink_link(ui, "Take the sheet", RED_PENCIL) {
                    self.request_print = Some(self.effective_pattern().clone());
                    self.open = false;
                }
            }

            if self.tool == DraftTool::Ring {
                ui.label(RichText::new("|").color(PAPER_EDGE));
                if ink_link(ui, "−", GRAPHITE) && self.ring_sides > 3 {
                    self.ring_sides -= 1;
                }
                ui.label(RichText::new(format!("{} sides", self.ring_sides)).color(INK));
                if ink_link(ui, "+", GRAPHITE) && self.ring_sides < 64 {
                    self.ring_sides += 1;
                }
            }

            if matches!(self.tool, DraftTool::Member | DraftTool::Ring) {
                ui.label(RichText::new("|").color(PAPER_EDGE));
                let p = PRESETS[self.preset.min(PRESETS.len() - 1)];
                if ink_link(ui, p.name, INK) {
                    self.preset = (self.preset + 1) % PRESETS.len();
                    self.on_edge = PRESETS[self.preset].default_edge;
                }
                let orient = if self.on_edge { "on edge" } else { "flat" };
                if ink_link(ui, orient, GRAPHITE) {
                    self.on_edge = !self.on_edge;
                }
            }

            if self.selected.is_some() && ink_link(ui, "erase", RED_PENCIL) {
                self.delete_selected();
            }
            if !self.undo.is_empty() && ink_link(ui, "undo", GRAPHITE) {
                self.do_undo();
            }

            ui.label(RichText::new("|").color(PAPER_EDGE));
            for (slip, label) in [
                (Slip::Ruler, "Ruler"),
                (Slip::Page, "Page"),
                (Slip::Folio, "Folio"),
            ] {
                let open = self.slip == Some(slip);
                let col = if open { RED_PENCIL } else { GRAPHITE };
                if ink_link(ui, label, col) {
                    self.slip = if open { None } else { Some(slip) };
                }
            }

            ui.label(RichText::new("|").color(PAPER_EDGE));
            if ink_link(ui, "Stake on Site", RED_PENCIL) {
                self.request_stake = true;
                self.open = false;
                self.slip = None;
            }
            if ink_link(ui, "Put Away (N)", GRAPHITE) {
                self.open = false;
                self.slip = None;
            }
            if let Some(msg) = &self.status {
                ui.label(RichText::new(msg).color(GRAPHITE).italics());
            }
        });
    }

    /// Small paper slip popover shown only when the player clicks `Ruler ▾`, `Page ▾`, or `Folio ▾`.
    pub(super) fn draw_slip(&mut self, ctx: &egui::Context, anchor: egui::Pos2) {
        let Some(slip) = self.slip else {
            return;
        };
        let frame = egui::Frame::NONE
            .fill(SLIP_BG)
            .stroke(Stroke::new(1.0, PAPER_EDGE))
            .inner_margin(egui::Margin::same(10));
        egui::Area::new(egui::Id::new("draft_slip"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor - Vec2::new(140.0, 145.0))
            .show(ctx, |ui| {
                let mut visuals = egui::Visuals::light();
                visuals.override_text_color = Some(INK);
                visuals.selection.bg_fill = RED_PENCIL;
                ui.style_mut().visuals = visuals;
                frame.show(ui, |ui| {
                    ui.set_min_width(270.0);
                    match slip {
                        Slip::Ruler => self.slip_ruler(ui),
                        Slip::Page => self.slip_page(ui),
                        Slip::Folio => self.slip_folio(ui),
                    }
                });
            });
    }

    fn slip_ruler(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Exact length (m):");
            ui.add(
                egui::TextEdit::singleline(&mut self.typed_len)
                    .hint_text("free")
                    .desired_width(60.0),
            );
        });
        ui.horizontal(|ui| {
            ui.label("Grid snap:");
            for (v, t) in [(0.10, "10cm"), (0.05, "5cm"), (0.01, "1cm"), (0.0, "Off")] {
                let on = (self.snap.grid_step - v).abs() < 1e-6;
                if ui.selectable_label(on, t).clicked() {
                    self.snap.grid_step = v;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.snap.endpoints, "Corners");
            ui.checkbox(&mut self.snap.angles, "15°");
            ui.checkbox(&mut self.snap.cross_refs, "Other pages");
        });
        ui.horizontal(|ui| {
            ui.label("Ring pieces:");
            ui.add(egui::DragValue::new(&mut self.ring_sides).range(3..=64));
            if ui.button("Center").clicked() {
                self.pan = [0.0, 0.5];
                self.zoom = 180.0;
            }
        });
    }

    fn slip_page(&mut self, ui: &mut egui::Ui) {
        // Widgets edit locals; a change goes through the undoable setters, so a
        // plane change (which reinterprets every member) is one undo step and
        // clears redo like every other edit.
        let idx = self.active_sheet;
        let Some(sheet) = self.folio.sheets.get(idx) else {
            return;
        };
        let (mut name, mut plane, mut offset) = (sheet.name.clone(), sheet.plane, sheet.offset);
        ui.horizontal(|ui| {
            ui.label("Name:");
            if ui
                .add(egui::TextEdit::singleline(&mut name).desired_width(130.0))
                .changed()
            {
                self.set_sheet_name(idx, name.clone());
            }
        });
        ui.horizontal(|ui| {
            let mut changed = false;
            for p in [SheetPlane::Side, SheetPlane::Front, SheetPlane::Top] {
                changed |= ui.selectable_value(&mut plane, p, p.label()).changed();
            }
            if changed {
                self.set_sheet_plane(idx, plane);
            }
        });
        let (_, _, off_label) = plane.axes_labels();
        ui.horizontal(|ui| {
            ui.label(format!("{off_label}:"));
            if ui
                .add(
                    egui::DragValue::new(&mut offset)
                        .speed(0.05)
                        .fixed_decimals(2),
                )
                .changed()
            {
                self.set_sheet_offset(idx, offset);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Trace Copy").clicked() {
                self.push_undo();
                let mut copy = self.folio.sheets[self.active_sheet].clone();
                copy.name = format!("{} copy", copy.name);
                copy.offset += 0.9;
                self.folio.sheets.push(copy);
                self.active_sheet = self.folio.sheets.len() - 1;
            }
            if ui.button("Flip L/R").clicked() {
                self.push_undo();
                self.folio.sheets[self.active_sheet].mirror_u(0.0);
            }
            if ui.button("Clear Page").clicked() {
                self.clear_active_sheet();
            }
            if self.folio.sheets.len() > 1 && ui.button("Tear Page").clicked() {
                self.push_undo();
                self.folio.sheets.remove(self.active_sheet);
                self.clamp_sheet();
                self.selected = None;
            }
        });
    }

    fn slip_folio(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Folio:");
            let mut name = self.folio.name.clone();
            if ui
                .add(egui::TextEdit::singleline(&mut name).desired_width(130.0))
                .changed()
            {
                self.set_folio_name(name.clone());
            }
            if ui.button("Save").clicked() {
                self.save_folio();
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Blank").clicked() {
                self.replace_folio(Folio::blank("Untitled"));
            }
            if ui.button("Footbridge").clicked() {
                self.replace_folio(Folio::starter_footbridge());
            }
            if ui.button("Windmill Tower").clicked() {
                self.replace_folio(Folio::starter_windmill_tower());
            }
            if ui.button("Clear Stake").clicked() {
                self.request_clear_stake = true;
            }
        });
        if !self.saved_names.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Saved:");
                for name in self.saved_names.clone() {
                    if ink_link(ui, &name, INK) {
                        self.load_folio(&name);
                        self.slip = None;
                    }
                }
            });
        }
    }
}

fn ink_link(ui: &mut egui::Ui, label: &str, color: Color32) -> bool {
    ui.add(egui::Button::new(RichText::new(label).color(color)).frame(false))
        .clicked()
}

impl DraftPad {
    /// Renames a sheet as one undo step (clearing redo): every Folio mutation takes
    /// this path, so a Page-slip edit is undoable like a drawn member and never
    /// leaves a stale redo armed to overwrite it (the slip widgets once wrote the
    /// sheet fields directly, bypassing the undo stack entirely).
    pub(super) fn set_sheet_name(&mut self, idx: usize, name: String) {
        let Some(sheet) = self.folio.sheets.get(idx) else {
            return;
        };
        if sheet.name == name {
            return;
        }
        self.push_undo();
        self.folio.sheets[idx].name = name;
    }

    /// Changes a sheet's plane as one undo step: its members' `(u, v)` are
    /// reinterpreted on the new plane, so the change must be reversible whole.
    pub(super) fn set_sheet_plane(&mut self, idx: usize, plane: SheetPlane) {
        let Some(sheet) = self.folio.sheets.get(idx) else {
            return;
        };
        if sheet.plane == plane {
            return;
        }
        self.push_undo();
        self.folio.sheets[idx].plane = plane;
    }

    /// Moves a sheet's plane offset (m) as one undo step; a non-finite offset is
    /// refused (it would stake the sheet at infinity).
    pub(super) fn set_sheet_offset(&mut self, idx: usize, offset: f64) {
        if !offset.is_finite() {
            return;
        }
        let Some(sheet) = self.folio.sheets.get(idx) else {
            return;
        };
        if sheet.offset.total_cmp(&offset) == std::cmp::Ordering::Equal {
            return;
        }
        self.push_undo();
        self.folio.sheets[idx].offset = offset;
    }

    /// Renames the Folio as one undo step (clearing redo, like every edit).
    pub(super) fn set_folio_name(&mut self, name: String) {
        if self.folio.name == name {
            return;
        }
        self.push_undo();
        self.folio.name = name;
    }
}
