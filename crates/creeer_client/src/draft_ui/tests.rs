//! DraftPad-level regression tests for the Carve pen on sheets without an
//! outline (REVIEW.md round 1 items 1–2). The semantics under test: the
//! starter pattern is pad-local (never persisted, never snapshotted) until
//! the first real draw on a sheet materialises it into that sheet's folio
//! data in exactly one undo step.

use super::DraftPad;
use crate::draft_ui::tools::DraftTool;
use creeer_building::draft::{Folio, Sheet, SheetPlane};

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

#[test]
fn changing_sheet_plane_is_undoable() {
    let mut pad = DraftPad::default();
    let original = pad.folio.clone();
    assert_eq!(pad.folio.sheets[0].plane, SheetPlane::Side);
    pad.set_sheet_plane(0, SheetPlane::Top);
    assert_eq!(pad.folio.sheets[0].plane, SheetPlane::Top);
    pad.do_undo();
    assert_eq!(
        pad.folio, original,
        "undo restores the plane, members and offsets whole"
    );
}

#[test]
fn a_sheet_edit_clears_redo() {
    let mut pad = DraftPad::default();
    pad.set_sheet_offset(0, 0.4);
    pad.do_undo();
    assert!(!pad.redo.is_empty(), "undo arms redo");
    pad.set_sheet_name(0, "Renamed".into());
    assert!(pad.redo.is_empty(), "a new edit clears redo");
    pad.do_redo();
    assert_eq!(pad.folio.sheets[0].name, "Renamed");
    // The folio name takes the same undoable path.
    pad.set_folio_name("Bridge".into());
    pad.do_undo();
    assert_ne!(pad.folio.name, "Bridge");
    assert!(!pad.redo.is_empty());
    pad.set_folio_name("Other".into());
    assert!(pad.redo.is_empty(), "renaming the folio clears redo too");
}

fn save_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("creeer-draft-save-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("test dir");
    dir
}

fn pad_named(name: &str, marker: &str) -> DraftPad {
    DraftPad {
        folio: Folio {
            name: name.into(),
            sheets: vec![Sheet::new(marker, SheetPlane::Side, 0.0)],
        },
        ..Default::default()
    }
}

#[test]
fn saving_a_colliding_name_does_not_overwrite() {
    let dir = save_dir("collide");
    pad_named("Bridge!", "First design")
        .save_folio_to(&dir)
        .expect("first save");
    let path = dir.join("Bridge_.ron");
    let first = std::fs::read_to_string(&path).expect("first file");
    assert!(first.contains("First design"), "{first}");
    // "Bridge?" sanitises to the same filename: the save must refuse, loudly,
    // rather than silently destroying the first design.
    let err = pad_named("Bridge?", "Second design")
        .save_folio_to(&dir)
        .expect_err("colliding save must refuse");
    assert!(err.contains("Bridge!"), "explains the collision: {err}");
    assert_eq!(
        std::fs::read_to_string(&path).expect("file intact"),
        first,
        "the first design survives"
    );
    // Saving the same folio again (same stored name) overwrites as normal.
    pad_named("Bridge!", "Revised design")
        .save_folio_to(&dir)
        .expect("same-name save");
    assert!(
        std::fs::read_to_string(&path)
            .expect("file")
            .contains("Revised design")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_save_leaves_the_previous_file_intact() {
    let dir = save_dir("atomic");
    pad_named("Bridge!", "Good design")
        .save_folio_to(&dir)
        .expect("first save");
    let path = dir.join("Bridge_.ron");
    let before = std::fs::read_to_string(&path).expect("file");
    // Sabotage the temp file the atomic write renames from: a directory there
    // makes the write fail before the target is touched.
    std::fs::create_dir(dir.join("Bridge_.ron.tmp")).expect("obstacle");
    let err = pad_named("Bridge!", "Replacement design")
        .save_folio_to(&dir)
        .expect_err("sabotaged save must fail");
    assert!(!err.is_empty());
    assert_eq!(
        std::fs::read_to_string(&path).expect("file intact"),
        before,
        "a failed save never truncates the previous file"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn snap_point_on_a_large_sheet_is_not_quadratic_per_frame() {
    use creeer_building::draft::{PlannedMember, Sheet, SheetPlane};
    // 2,000 members: the intersections are O(n^2) to compute once, but hovering
    // the pad must not recompute them every frame — they are cached against the
    // folio revision and rebuilt only when the folio changes.
    let mut pad = DraftPad::default();
    let mut sheet = Sheet::new("Big", SheetPlane::Side, 0.0);
    for i in 0..2000 {
        #[allow(clippy::cast_precision_loss)]
        let x = -10.0 + (i as f64) * 0.01;
        sheet.members.push(PlannedMember {
            start: [x, -1.0],
            end: [x, 1.0],
            width: 0.1,
            thickness: 0.05,
            part_name: None,
            on_edge: true,
        });
    }
    // One horizontal crossing every vertical: 2,000 intersections.
    sheet.members.push(PlannedMember {
        start: [-11.0, 0.0],
        end: [11.0, 0.0],
        width: 0.1,
        thickness: 0.05,
        part_name: None,
        on_edge: true,
    });
    pad.folio = Folio {
        name: "Big".into(),
        sheets: vec![sheet],
    };
    pad.active_sheet = 0;
    let (_, first) = pad.snap_cache();
    assert_eq!(first.len(), 2000, "every vertical crossed once");
    // A direct edit that does not bump the revision (not a pad mutation path)
    // leaves the cache standing: hovering stays O(1) in the intersections.
    pad.folio.sheets[0].members.push(PlannedMember {
        start: [-11.0, 0.5],
        end: [11.0, 0.5],
        width: 0.1,
        thickness: 0.05,
        part_name: None,
        on_edge: true,
    });
    let (_, second) = pad.snap_cache();
    assert_eq!(second.len(), 2000, "cached against the revision");
    // A real pad mutation bumps the revision and the cache rebuilds.
    pad.push_undo();
    let (_, third) = pad.snap_cache();
    assert_eq!(third.len(), 4000, "rebuilt after a folio mutation");
}

#[test]
fn drawing_past_the_sheet_cap_is_refused_with_a_status() {
    use creeer_building::draft::{MAX_MEMBERS_PER_SHEET, PlannedMember, Sheet, SheetPlane};
    let mut pad = DraftPad::default();
    let mut sheet = Sheet::new("Full", SheetPlane::Side, 0.0);
    for _ in 0..MAX_MEMBERS_PER_SHEET {
        sheet.members.push(PlannedMember {
            start: [0.0, 0.0],
            end: [1.0, 0.0],
            width: 0.1,
            thickness: 0.05,
            part_name: None,
            on_edge: true,
        });
    }
    pad.folio = Folio {
        name: "Full".into(),
        sheets: vec![sheet],
    };
    pad.tool = DraftTool::Member;
    pad.drag_start = Some([0.0, 0.0]);
    super::canvas::handle_left_click(&mut pad, [1.0, 0.0]);
    assert_eq!(
        pad.folio.sheets[0].members.len(),
        MAX_MEMBERS_PER_SHEET,
        "no member past the cap"
    );
    assert!(pad.status.is_some(), "the player is told: {:?}", pad.status);
    assert!(pad.drag_start.is_none(), "the stroke ends");
}

/// Fix round 1 item 12: a print queued with no world aim point sends
/// nothing (and is consumed — a later aim must not fire it).
#[test]
fn a_print_with_no_aim_point_sends_nothing() {
    use creeer_math::glam::DVec3;
    fn print_pad() -> DraftPad {
        DraftPad {
            request_print: Some(creeer_building::radial_pattern::RadialPattern::gear_guide(
                12,
            )),
            ..Default::default()
        }
    }
    let mut pad = print_pad();
    assert!(pad.print_at(None).is_none(), "sky aim: no command is built");
    assert!(
        pad.request_print.is_none(),
        "the queued print is consumed, not fired at a later aim"
    );
    let mut pad = print_pad();
    let print = pad
        .print_at(Some(DVec3::new(1.0, 2.0, 3.0)))
        .expect("an aimed print builds the command payload");
    assert_eq!(print.at, DVec3::new(1.0, 2.0, 3.0));
    assert_eq!(print.symmetry, 12);
}

#[test]
fn a_non_finite_sheet_offset_is_ignored() {
    let mut pad = DraftPad::default();
    let before = pad.folio.sheets[0].offset;
    let undo_len = pad.undo.len();
    pad.set_sheet_offset(0, f64::INFINITY);
    pad.set_sheet_offset(0, f64::NAN);
    assert_eq!(pad.folio.sheets[0].offset, before);
    assert_eq!(pad.undo.len(), undo_len, "no phantom undo step");
}
