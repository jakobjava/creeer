//! Pen & paper 2D drafting pad UI (G3.0, ADR-0044): strictly 2D white drafting paper organised
//! into multi-sheet [`Folio`]s, saved as RON files in `drawings/`.
mod bars;
mod canvas;
mod draw;
mod radial_draw;
mod save;
#[cfg(test)]
mod tests;
pub mod tools;
use creeer_building::draft::{Folio, Sheet, SheetPlane};
use creeer_building::radial_pattern::{PartKind, RadialPattern};
use creeer_math::glam::DVec3;
use creeer_net::message::PatternPrint;
use creeer_ui::egui;
use std::path::Path;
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
    /// Index of the active sheet's working radial-symmetry pattern
    /// (`DraftTool::Carve`) inside that sheet's `outlines`; the pattern
    /// itself lives in the [`Folio`] so it persists in RON and undo.
    pub(super) pattern_idx: usize,
    /// Pad-local starter pattern shown on sheets with no outline yet.
    /// Never persisted or snapshotted; materialised into the active sheet
    /// (in exactly one undo step) by the first real draw there.
    pub(super) starter_pattern: RadialPattern,
    /// Set by clicking "Stake on Site" or "Clear Stake" inside the pad.
    pub request_stake: bool,
    pub request_clear_stake: bool,
    /// Set by the Carve strip's Print link: the pattern to print as a
    /// paper sheet in the world (research §4 step 5).
    pub request_print: Option<RadialPattern>,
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
            pattern_idx: 0,
            starter_pattern: RadialPattern::gear_guide(12),
            request_stake: false,
            request_clear_stake: false,
            request_print: None,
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

    /// Records the current Folio on the undo stack before mutating it (clearing redo
    /// and bumping the revision: the one path every Folio mutation takes, so caches
    /// and engagements never outlive an edit).
    pub(super) fn push_undo(&mut self) {
        self.undo.push(self.folio.clone());
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision = self.revision.wrapping_add(1);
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

    /// The active sheet's working pattern, if it has one yet.
    pub(super) fn pattern(&self) -> Option<&RadialPattern> {
        let sheet = self.folio.sheets.get(self.active_sheet)?;
        sheet
            .outlines
            .get(self.pattern_idx.min(sheet.outlines.len().saturating_sub(1)))
    }
    /// The pattern the pen draws with: the active sheet's own, or the
    /// pad-local starter while the sheet has none (always exists, so the
    /// pen is never silently dead — REVIEW.md round 1 item 1).
    pub(super) fn effective_pattern(&self) -> &RadialPattern {
        self.pattern().unwrap_or(&self.starter_pattern)
    }
    /// Takes a queued print (the Carve strip's Print link) as the wire
    /// fields for the server to make the sheet at `at` (m, world). With
    /// no aim point (`None`: the crosshair met no world) the queued
    /// print is consumed and nothing is built — no mid-air sheet, and
    /// no stale print firing at a later aim.
    pub fn print_at(&mut self, at: Option<DVec3>) -> Option<PatternPrint> {
        let p = self.request_print.take()?;
        let at = at?;
        let kind = match p.kind {
            PartKind::Gear => 0,
            PartKind::Cam => 1,
            PartKind::Wheel => 2,
        };
        Some(PatternPrint {
            name: p.name,
            kind,
            symmetry: p.symmetry,
            pitch_radius: p.pitch_radius,
            bore_radius: p.bore_radius,
            thickness: p.thickness,
            points: p.sector_points,
            at,
        })
    }
    /// Mutable access to the active sheet's pattern. Precondition: the
    /// sheet has an outline (see [`Self::ensure_pattern_for_edit`]).
    fn pattern_existing_mut(&mut self) -> &mut RadialPattern {
        self.clamp_sheet();
        let last = self.folio.sheets[self.active_sheet].outlines.len() - 1;
        self.pattern_idx = self.pattern_idx.min(last);
        &mut self.folio.sheets[self.active_sheet].outlines[self.pattern_idx]
    }
    /// The active sheet's pattern for editing, materialising the pad-local
    /// starter into the folio first when the sheet has none. Materialisation
    /// snapshots exactly once here; callers editing an existing pattern must
    /// snapshot themselves (`push_undo`) before calling — never both for one
    /// edit (one user action = one undo step, redo cleared once).
    pub(super) fn ensure_pattern_for_edit(&mut self) -> &mut RadialPattern {
        self.clamp_sheet();
        if self.pattern().is_none() {
            self.push_undo();
            let starter = self.starter_pattern.clone();
            self.folio.sheets[self.active_sheet].outlines.push(starter);
            self.pattern_idx = self.folio.sheets[self.active_sheet].outlines.len() - 1;
        }
        self.pattern_existing_mut()
    }
    /// Runs a pattern edit with the correct snapshot: folio patterns are
    /// snapshotted before editing; the pad-local starter edits snapshot
    /// nothing and persist nothing (it is not folio data yet).
    pub(super) fn with_pattern_edit(&mut self, edit: impl FnOnce(&mut RadialPattern)) {
        if self.pattern().is_some() {
            self.push_undo();
            edit(self.pattern_existing_mut());
        } else {
            edit(&mut self.starter_pattern);
        }
    }
    /// One Carve canvas click at sheet point `pt` (metres): materialises the
    /// starter into the active sheet on first draw there, then adds the point.
    pub(super) fn carve_click(&mut self, pt: [f64; 2]) {
        let ok = {
            let eff = self.effective_pattern();
            let r = tools::dist(pt, [0.0, 0.0]);
            r >= eff.bore_radius * 1.12 && r <= 0.55
        };
        if !ok {
            return;
        }
        if self.pattern().is_some() {
            self.push_undo();
        }
        self.ensure_pattern_for_edit().add_radial_point(pt);
    }
    /// One Carve right-click erase at `pt` within `tol` metres of a sector
    /// point (starter included, materialising it first). Returns removed.
    pub(super) fn carve_erase(&mut self, pt: [f64; 2], tol: f64) -> bool {
        if !self.effective_pattern().hits_point(pt, tol) {
            return false;
        }
        if self.pattern().is_some() {
            self.push_undo();
        }
        self.ensure_pattern_for_edit().remove_at(pt, tol)
    }
    /// Selects a tool (the bottom-strip buttons route through here).
    /// Entering Carve shows the effective pattern; it creates nothing.
    pub(super) fn select_tool(&mut self, tool: DraftTool) {
        self.tool = tool;
        self.drag_start = None;
        if tool == DraftTool::Carve {
            self.pan = [0.0, 0.0];
            self.zoom = 760.0;
        }
    }
    /// Switches the active sheet tab.
    pub(super) fn select_sheet(&mut self, idx: usize) {
        self.active_sheet = idx;
        self.pattern_idx = 0;
        self.selected = None;
        self.drag_start = None;
    }
    /// The "+ sheet" tab: appends a blank Side sheet and activates it.
    pub(super) fn add_sheet(&mut self) {
        self.push_undo();
        let n = self.folio.sheets.len() + 1;
        self.folio
            .sheets
            .push(Sheet::new(format!("Page {n}"), SheetPlane::Side, 0.0));
        self.active_sheet = self.folio.sheets.len() - 1;
        self.pattern_idx = 0;
    }
    /// Page-slip Clear Page: blanks the active sheet (members, guides, outlines).
    pub(super) fn clear_active_sheet(&mut self) {
        self.push_undo();
        let sheet = &mut self.folio.sheets[self.active_sheet];
        sheet.members.clear();
        sheet.guides.clear();
        sheet.outlines.clear();
        self.pattern_idx = 0;
        self.selected = None;
    }
    /// Replaces the whole folio as one undoable step (load / starter folios).
    pub(super) fn replace_folio(&mut self, folio: Folio) {
        self.push_undo();
        self.folio = folio;
        self.active_sheet = 0;
        self.pattern_idx = 0;
        self.selected = None;
        self.drag_start = None;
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
    pub(super) fn load_folio(&mut self, name: &str) {
        let path = Path::new(DRAWINGS_DIR).join(format!("{name}.ron"));
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| Folio::from_ron(&t))
        {
            Ok(loaded) => {
                self.replace_folio(loaded);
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
