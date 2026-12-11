//! Pen & paper 2D drafting pad UI (G3.0, ADR-0044): strictly 2D white drafting paper organised
//! into multi-sheet [`Folio`]s, saved as RON files in `drawings/`.

mod bars;
mod canvas;
mod carve_draw;
mod draw;
pub mod tools;

use creeer_building::carve_pattern::CarvePattern;
use creeer_building::draft::{Folio, Sheet, SheetPlane};
use creeer_ui::egui;
use std::path::{Path, PathBuf};
use tools::{DraftTool, PRESETS, SnapSettings};

/// Directory where user-saved Folios are stored as RON files.
const DRAWINGS_DIR: &str = "drawings";

/// Currently selected 2D item on the active sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Selection {
    Member(usize),
    Guide(usize),
}

/// Optional small paper-slip popover opened from the bottom margin strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slip {
    Ruler,
    Page,
    Folio,
}

/// Interactive state of the 2D white-paper drafting pad.
#[derive(Debug)]
pub struct DraftPad {
    pub open: bool,
    pub folio: Folio,
    pub active_sheet: usize,
    pub tool: DraftTool,
    pub preset: usize,
    pub on_edge: bool,
    /// Number of straight member segments used by [`DraftTool::Ring`] (`3..=64`).
    pub ring_sides: usize,
    pub snap: SnapSettings,
    pub(super) pan: [f64; 2],
    pub(super) zoom: f64,
    pub(super) drag_start: Option<[f64; 2]>,
    pub(super) typed_len: String,
    pub(super) selected: Option<Selection>,
    pub(super) slip: Option<Slip>,
    pub(super) undo: Vec<Folio>,
    pub(super) redo: Vec<Folio>,
    /// Bumped by every Folio mutation (edit, undo/redo, load): engaged slot ids are raw
    /// sheet/member indices, so a changed revision means they may denote a neighbour now
    /// and the engagement must be released (`draft_snap`); the pad's caches key on it too.
    pub(super) revision: u64,
    pub(super) cache: tools::PadCache,
    pub(super) status: Option<String>,
    pub(super) saved_names: Vec<String>,
    /// Active 2D radial-symmetry part pattern drawn on the white paper (`DraftTool::Carve`).
    pub carve_pattern: CarvePattern,
    /// Set by clicking "Stake on Site" or "Clear Stake" inside the pad.
    pub request_stake: bool,
    pub request_clear_stake: bool,
}

impl Default for DraftPad {
    fn default() -> Self {
        let mut pad = Self {
            open: false,
            folio: Folio::starter_footbridge(),
            active_sheet: 0,
            tool: DraftTool::Member,
            preset: 0,
            on_edge: PRESETS[0].default_edge,
            ring_sides: 12,
            snap: SnapSettings::default(),
            pan: [0.0, 0.5],
            zoom: 180.0,
            drag_start: None,
            typed_len: String::new(),
            selected: None,
            slip: None,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            cache: tools::PadCache::default(),
            status: None,
            saved_names: Vec::new(),
            carve_pattern: CarvePattern::gear_guide(12),
            request_stake: false,
            request_clear_stake: false,
        };
        pad.refresh_saved();
        pad
    }
}

impl DraftPad {
    /// The Folio's mutation counter (see the `revision` field): anything keyed by raw
    /// sheet/member indices compares against this before trusting them.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Records `before` on the undo stack (clearing redo) and bumps the revision: the one
    /// path every Folio mutation takes, so caches and engagements never outlive an edit.
    pub(super) fn record_undo(&mut self, before: Folio) {
        self.undo.push(before);
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    /// Records the current Folio on the undo stack before mutating it.
    pub(super) fn push_undo(&mut self) {
        let before = self.folio.clone();
        self.record_undo(before);
    }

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
        if sheet.offset == offset {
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

    pub(super) fn do_undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(self.folio.clone());
            self.folio = prev;
            self.revision = self.revision.wrapping_add(1);
            self.clamp_sheet();
            self.selected = None;
            self.drag_start = None;
        }
    }

    pub(super) fn do_redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.folio.clone());
            self.folio = next;
            self.revision = self.revision.wrapping_add(1);
            self.clamp_sheet();
            self.selected = None;
            self.drag_start = None;
        }
    }

    pub(super) fn clamp_sheet(&mut self) {
        if self.folio.sheets.is_empty() {
            self.folio
                .sheets
                .push(Sheet::new("Side Elevation", SheetPlane::Side, 0.0));
        }
        self.active_sheet = self.active_sheet.min(self.folio.sheets.len() - 1);
    }

    fn refresh_saved(&mut self) {
        let Ok(entries) = std::fs::read_dir(DRAWINGS_DIR) else {
            self.saved_names.clear();
            return;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension().and_then(|s| s.to_str()) == Some("ron"))
                    .then(|| p.file_stem().and_then(|s| s.to_str()).map(str::to_owned))
                    .flatten()
            })
            .collect();
        names.sort();
        self.saved_names = names;
    }

    pub(super) fn save_folio(&mut self) {
        match self.save_folio_to(Path::new(DRAWINGS_DIR)) {
            Ok(path) => {
                self.status = Some(format!("Saved {}", path.display()));
                self.refresh_saved();
            }
            Err(e) => self.status = Some(format!("Save failed: {e}")),
        }
    }

    /// Saves the Folio as `{sanitised name}.ron` under `dir`, returning the path.
    /// Two protections a hand-written drawings folder needs: a different folio
    /// whose name sanitises to the same file ("Bridge!" / "Bridge?") is refused
    /// rather than silently overwritten — its only copy would be gone — and the
    /// write is atomic (temp file in the same directory, renamed over the
    /// target), so a crash mid-save truncates the temp file, never the drawing.
    /// Re-saving the same folio (same stored name) overwrites as normal.
    ///
    /// # Errors
    /// If the name is empty, the target holds a different (or unreadable) folio,
    /// or the write/rename fails.
    pub(super) fn save_folio_to(&mut self, dir: &Path) -> Result<PathBuf, String> {
        let safe = sanitise_name(&self.folio.name);
        if safe.is_empty() {
            return Err("Give the Folio a name first".into());
        }
        let path: PathBuf = dir.join(format!("{safe}.ron"));
        if path.exists() {
            let existing = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|text| Folio::from_ron(&text));
            match existing {
                Ok(existing) if existing.name != self.folio.name => {
                    return Err(format!(
                        "a different folio {:?} already saves as {}; give this one another name instead of overwriting it",
                        existing.name,
                        path.display()
                    ));
                }
                Ok(_) => {}
                Err(e) => {
                    return Err(format!(
                        "{} exists but could not be read ({e}); not overwritten",
                        path.display()
                    ));
                }
            }
        }
        let text = self.folio.to_ron()?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp: PathBuf = dir.join(format!("{safe}.ron.tmp"));
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(path)
    }

    pub(super) fn load_folio(&mut self, name: &str) {
        let path = Path::new(DRAWINGS_DIR).join(format!("{name}.ron"));
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| Folio::from_ron(&t))
        {
            Ok(loaded) => {
                self.push_undo();
                self.folio = loaded;
                self.active_sheet = 0;
                self.selected = None;
                self.drag_start = None;
                self.status = Some(format!("Loaded {name}"));
            }
            Err(e) => self.status = Some(format!("Load failed: {e}")),
        }
    }

    pub(super) fn delete_selected(&mut self) {
        let Some(sel) = self.selected.take() else {
            return;
        };
        self.push_undo();
        let sheet = &mut self.folio.sheets[self.active_sheet];
        match sel {
            Selection::Member(i) if i < sheet.members.len() => {
                sheet.members.remove(i);
            }
            Selection::Guide(i) if i < sheet.guides.len() => {
                sheet.guides.remove(i);
            }
            _ => {}
        }
    }

    /// Renders the white-paper 2D drafting pad window when `self.open` is true.
    pub fn window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        self.clamp_sheet();
        if !ctx.egui_wants_keyboard_input() {
            ctx.input(|i| {
                if i.modifiers.ctrl && i.key_pressed(egui::Key::Z) {
                    self.do_undo();
                } else if i.modifiers.ctrl && i.key_pressed(egui::Key::Y) {
                    self.do_redo();
                } else if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                    self.delete_selected();
                }
            });
        }
        let full = ctx.content_rect();
        // Gently dim the 3D world behind the sheet of paper.
        let bg = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("paper_dim"),
        ));
        bg.rect_filled(full, 0.0, egui::Color32::from_black_alpha(115));

        let sheet_w = (full.width() * 0.86).clamp(620.0, 1380.0);
        let sheet_h = (full.height() * 0.84).clamp(440.0, 820.0);
        let sheet_rect = egui::Rect::from_center_size(full.center(), egui::vec2(sheet_w, sheet_h));
        // Soft drop shadow beneath the sheet of paper.
        bg.rect_filled(
            sheet_rect.translate(egui::vec2(5.0, 6.0)),
            1.0,
            egui::Color32::from_black_alpha(80),
        );

        let mut slip_anchor = sheet_rect.center_bottom();
        egui::Area::new(egui::Id::new("bare_paper_sheet"))
            .order(egui::Order::Middle)
            .fixed_pos(sheet_rect.left_top() - egui::vec2(0.0, 26.0))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                self.page_tabs_row(ui);
                let paper_frame = egui::Frame::NONE
                    .fill(draw::PAPER_BG)
                    .stroke(egui::Stroke::new(1.0, draw::PAPER_EDGE));
                paper_frame.show(ui, |ui| {
                    ui.set_width(sheet_w);
                    let canvas_h = (sheet_h - 32.0).max(300.0);
                    canvas::draw_canvas(self, ui, egui::vec2(sheet_w, canvas_h));
                    let strip_frame = egui::Frame::NONE
                        .fill(egui::Color32::from_rgb(252, 252, 253))
                        .inner_margin(egui::Margin::symmetric(12, 6));
                    let resp = strip_frame.show(ui, |ui| {
                        ui.set_width(sheet_w - 24.0);
                        self.bottom_ink_strip(ui);
                    });
                    slip_anchor = resp.response.rect.center_top();
                });
            });
        self.draw_slip(ctx, slip_anchor);
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

fn sanitise_name(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
