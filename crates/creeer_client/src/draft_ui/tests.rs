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
