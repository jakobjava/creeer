use crate::draft::{Folio, MAX_MEMBERS_PER_SHEET, PlannedMember, Sheet, SheetPlane};
use creeer_math::Frame64;

fn member(start: [f64; 2], end: [f64; 2], width: f64, thickness: f64) -> PlannedMember {
    PlannedMember {
        start,
        end,
        width,
        thickness,
        part_name: None,
        on_edge: false,
    }
}
fn one_sheet_folio(member: PlannedMember) -> Folio {
    let mut sheet = Sheet::new("Side", SheetPlane::Side, 0.0);
    sheet.members.push(member);
    Folio {
        name: "Bad".into(),
        sheets: vec![sheet],
    }
}
#[test]
fn from_ron_rejects_a_nan_member() {
    let folio = one_sheet_folio(member([f64::NAN, 0.0], [1.0, 0.0], 0.1, 0.05));
    let ron = folio.to_ron().expect("serialize");
    assert!(
        Folio::from_ron(&ron).is_err(),
        "a NaN coordinate must not load: {ron}"
    );
}
#[test]
fn from_ron_rejects_negative_width_and_infinite_offset() {
    let folio = one_sheet_folio(member([0.0, 0.0], [1.0, 0.0], -0.1, 0.05));
    let ron = folio.to_ron().expect("serialize");
    assert!(
        Folio::from_ron(&ron).is_err(),
        "a negative width must not load (the eraser could never hit it)"
    );
    let mut folio = one_sheet_folio(member([0.0, 0.0], [1.0, 0.0], 0.1, 0.05));
    folio.sheets[0].offset = f64::INFINITY;
    let ron = folio.to_ron().expect("serialize");
    assert!(
        Folio::from_ron(&ron).is_err(),
        "an infinite offset must not load"
    );
}
#[test]
fn world_slots_skip_a_non_finite_member() {
    let folio = one_sheet_folio(member([f64::NAN, 0.0], [1.0, 0.0], 0.1, 0.05));
    assert!(
        folio.world_slots(Frame64::IDENTITY, None).is_empty(),
        "NaN members make NaN slots drawn every frame"
    );
    let folio = one_sheet_folio(member([0.0, 0.0], [f64::INFINITY, 0.0], 0.1, 0.05));
    assert!(
        folio.world_slots(Frame64::IDENTITY, None).is_empty(),
        "infinite members make infinite slots"
    );
}
#[test]
fn cross_ref_at_a_near_miss_tip_and_with_true_extents() {
    // A diagonal brace on the Side sheet ending 1 cm short of the Top (deck)
    // plane: its tick belongs at its tip (the end nearest the plane), not at the
    // projected midpoint of the whole member, and its box must be sized by its
    // true footprint on the deck: width 0.10 m lies along the deck's X (u) for a
    // member drawn on a Side sheet, thickness 0.075 m along Z (v).
    let mut side = Sheet::new("Side", SheetPlane::Side, 0.0);
    side.members
        .push(member([0.0, 0.0], [1.0, 0.165], 0.10, 0.075));
    // A vertical post ending at the same near-miss height: its tick carries the
    // cross-section footprint (width along deck X, thickness along deck Z).
    side.members
        .push(member([3.0, 0.0], [3.0, 0.165], 0.10, 0.075));
    // A zero-length member emits no tick.
    side.members
        .push(member([2.0, 0.175], [2.0, 0.175], 0.10, 0.075));
    let top = Sheet::new("Deck Plan", SheetPlane::Top, 0.175);
    let folio = Folio {
        name: "Ticks".into(),
        sheets: vec![side, top],
    };
    let refs = folio.cross_references(1);
    assert_eq!(refs.len(), 2, "degenerate member must not tick: {refs:?}");
    let diag = refs
        .iter()
        .find(|r| (r.at[0] - 1.0).abs() < 1e-9 && r.at[1].abs() < 1e-9)
        .unwrap_or_else(|| panic!("tick at the near-miss tip, got {refs:?}"));
    let _ = diag;
    let post = refs
        .iter()
        .find(|r| (r.at[0] - 3.0).abs() < 1e-9 && r.at[1].abs() < 1e-9)
        .expect("post tick at its (u, v)");
    assert!(
        (post.half_u - 0.05).abs() < 1e-9 && (post.half_v - 0.0375).abs() < 1e-9,
        "true footprint halves (0.05, 0.0375), got ({}, {})",
        post.half_u,
        post.half_v
    );

    // The shipped starter: a handrail post (width 0.10 in X, thickness 0.075 in Z)
    // crossing the Deck Plan draws half_u 0.05 / half_v 0.0375, not the reverse.
    let starter = Folio::starter_footbridge();
    let refs = starter.cross_references(2);
    let post = refs
        .iter()
        .find(|r| (r.at[0] - (-1.1)).abs() < 1e-6 && (r.at[1] - (-0.45)).abs() < 1e-6)
        .expect("left-front post tick");
    assert!(
        (post.half_u - 0.05).abs() < 1e-9 && (post.half_v - 0.0375).abs() < 1e-9,
        "starter post halves (0.05, 0.0375), got ({}, {})",
        post.half_u,
        post.half_v
    );
}
#[test]
fn loading_an_oversized_folio_is_rejected() {
    let mut sheet = Sheet::new("Big", SheetPlane::Side, 0.0);
    for _ in 0..=MAX_MEMBERS_PER_SHEET {
        sheet
            .members
            .push(member([0.0, 0.0], [1.0, 0.0], 0.1, 0.05));
    }
    let folio = Folio {
        name: "Big".into(),
        sheets: vec![sheet],
    };
    let ron = folio.to_ron().expect("serialize");
    assert!(
        Folio::from_ron(&ron).is_err(),
        "a folio past the member cap must not load (instant pad freeze)"
    );
}
