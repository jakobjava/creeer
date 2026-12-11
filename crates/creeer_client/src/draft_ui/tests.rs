use super::*;
use creeer_building::draft::SheetPlane;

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
    let mut pad = DraftPad::default();
    pad.folio = Folio {
        name: name.into(),
        sheets: vec![Sheet::new(marker, SheetPlane::Side, 0.0)],
    };
    pad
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
