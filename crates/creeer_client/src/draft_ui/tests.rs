//! DraftPad-level regression tests for the Carve pen on sheets without an
//! outline (REVIEW.md round 1 items 1–2). The semantics under test: the
//! starter pattern is pad-local (never persisted, never snapshotted) until
//! the first real draw on a sheet materialises it into that sheet's folio
//! data in exactly one undo step.

use super::DraftPad;
use crate::draft_ui::tools::DraftTool;
use creeer_building::draft::Folio;

/// A click well inside the starter 12-tooth gear's annulus (≈0.141 m at
/// ≈8°, between existing sector points, so it inserts a fifth point).
const CLICK: [f64; 2] = [0.14, 0.02];

fn carve_pad() -> DraftPad {
    let mut pad = DraftPad::default();
    pad.select_tool(DraftTool::Carve);
    pad
}

#[test]
fn carve_click_creates_a_pattern_on_a_switched_sheet_without_reclicking_carve() {
    let mut pad = carve_pad();
    pad.select_sheet(1);
    assert!(
        pad.folio.sheets[1].outlines.is_empty(),
        "sheet 2 starts outline-less"
    );
    // The starter is shown (effective pattern) before any draw.
    assert_eq!(pad.effective_pattern().symmetry, 12);
    pad.carve_click(CLICK);
    assert_eq!(
        pad.folio.sheets[1].outlines.len(),
        1,
        "click materialised sheet 2's pattern"
    );
    assert_eq!(
        pad.folio.sheets[1].outlines[0].sector_points.len(),
        5,
        "starter 4 + clicked point"
    );
    assert!(
        pad.folio.sheets[0].outlines.is_empty(),
        "other sheets untouched"
    );
    assert!(pad.folio.sheets[2].outlines.is_empty());
}

#[test]
fn carve_click_after_load_and_after_undo_to_an_outlineless_folio_still_draws() {
    let mut pad = carve_pad();
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[0].outlines.len(), 1);
    // Undo returns to the outline-less folio in one step…
    pad.do_undo();
    assert!(pad.folio.sheets[0].outlines.is_empty());
    // …and the pen still draws there with no tool re-click.
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[0].outlines.len(), 1);
    assert_eq!(pad.folio.sheets[0].outlines[0].sector_points.len(), 5);
    // Loading a fresh folio (outline-less) behaves the same.
    pad.replace_folio(Folio::blank("Loaded"));
    assert!(pad.folio.sheets[0].outlines.is_empty());
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[0].outlines.len(), 1);
}

#[test]
fn add_sheet_then_carve_click_draws_on_the_new_sheet() {
    let mut pad = carve_pad();
    let before = pad.folio.sheets.len();
    pad.add_sheet();
    assert_eq!(pad.folio.sheets.len(), before + 1);
    assert_eq!(pad.active_sheet, before);
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[before].outlines.len(), 1);
    assert!(pad.folio.sheets[0].outlines.is_empty());
}

#[test]
fn clear_page_then_carve_click_recreates_the_pattern() {
    let mut pad = carve_pad();
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[0].outlines.len(), 1);
    pad.clear_active_sheet();
    let sheet = &pad.folio.sheets[0];
    assert!(sheet.outlines.is_empty() && sheet.members.is_empty() && sheet.guides.is_empty());
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[0].outlines.len(), 1);
    assert_eq!(pad.folio.sheets[0].outlines[0].sector_points.len(), 5);
}

#[test]
fn entering_carve_tool_alone_persists_nothing_and_snapshots_nothing() {
    // Item 2 semantics: tool entry shows the pad-local starter only.
    let mut pad = DraftPad::default();
    pad.select_tool(DraftTool::Carve);
    assert!(pad.folio.sheets[pad.active_sheet].outlines.is_empty());
    assert!(pad.undo.is_empty(), "tool click must not snapshot");
    let ron = pad.folio.to_ron().expect("serialize");
    let loaded = Folio::from_ron(&ron).expect("deserialize");
    assert!(loaded.sheets.iter().all(|s| s.outlines.is_empty()));
    assert_eq!(pad.effective_pattern().symmetry, 12, "starter still shown");
}

#[test]
fn first_draw_materialises_in_one_undo_step_and_redo_restores_it() {
    let mut pad = carve_pad();
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[0].outlines.len(), 1);
    pad.do_undo();
    assert!(
        pad.folio.sheets[0].outlines.is_empty(),
        "one undo removes draw + materialisation"
    );
    pad.do_redo();
    assert_eq!(pad.folio.sheets[0].outlines.len(), 1);
    assert_eq!(pad.folio.sheets[0].outlines[0].sector_points.len(), 5);
}

#[test]
fn pattern_edits_before_first_draw_touch_only_the_starter() {
    let mut pad = carve_pad();
    pad.with_pattern_edit(|p| p.set_symmetry(36));
    assert!(
        pad.folio.sheets[0].outlines.is_empty(),
        "starter edit stays pad-local"
    );
    assert!(pad.undo.is_empty(), "starter edit snapshots nothing");
    assert_eq!(pad.effective_pattern().symmetry, 36);
    // The first real draw materialises the edited starter.
    pad.carve_click(CLICK);
    assert_eq!(pad.folio.sheets[0].outlines[0].symmetry, 36);
}

#[test]
fn eraser_after_switching_sheets_materialises_then_erases_in_one_step() {
    let mut pad = carve_pad();
    pad.select_sheet(2);
    // Erase a starter point: materialises (one snapshot) and removes it.
    let target = pad.effective_pattern().sector_points[0];
    assert!(pad.carve_erase(target, 0.01));
    assert_eq!(pad.folio.sheets[2].outlines.len(), 1);
    assert_eq!(pad.folio.sheets[2].outlines[0].sector_points.len(), 3);
    pad.do_undo();
    assert!(pad.folio.sheets[2].outlines.is_empty());
}
