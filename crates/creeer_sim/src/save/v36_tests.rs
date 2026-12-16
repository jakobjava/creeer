//! Version 36's fixture (fire step 9): each `HOTS` section entry keeps
//! one live hearth's exact continuation state (per-lump fuel books,
//! gas layers, warm starts) keyed by its bed entity, so a clamp or
//! forge bed resumes bit for bit after save/load. Older saves carry
//! no `HOTS` section and read with no hearth state (sites rebuild
//! from their persisted bulks, the pre-36 behaviour) — the one
//! migration site. The v34 fixture beside it proves that migration.

use super::Save;
use super::tests::scene;
use crate::enclosure::EnclosureRegistry;
use crate::enclosure_tests::{pile_spec, totals};
use crate::save::SavedHearth;

/// A scene whose save carries one hearth snapshot (bed entity 7),
/// taken mid-burn from the vented pile rig.
fn hearth_scene() -> Save {
    let mut reg = EnclosureRegistry::default();
    assert_eq!(
        reg.rebuild(pile_spec(0.10, 425.0 + 273.15, false, 0.0, 0.15)),
        1
    );
    for _ in 0..120 {
        reg.step(1.0);
    }
    let (char_kg, _, _) = totals(&reg);
    assert!(char_kg > 0.0, "the snapshot rig must be mid-burn");
    let mut save = scene();
    save.hearths = vec![SavedHearth {
        bed: 7,
        airflow_m3_s: 0.0025,
        exchange_area_m2: 0.01,
        crucible_emissivity: 0.8,
        state: reg.enclosures()[0].hearth().snapshot(),
    }];
    save
}

/// Version 36 keeps the hearth state: reading the fixture back finds
/// the snapshot, and re-saving reproduces its bytes.
#[test]
fn the_version_36_fixture_reads_as_it_was_saved() {
    let save = super::decoded::reads_as_before("v36_g3_world");
    assert_eq!(super::VERSION, 38);
    assert_eq!(
        save.hearths.len(),
        1,
        "the fixture's hearth survives the read"
    );
    let kept = &save.hearths[0];
    assert_eq!(kept.bed, 7);
    assert!((kept.airflow_m3_s - 0.0025).abs() < 1e-15);
    let again = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(again.to_bytes(), save.to_bytes());
    assert_eq!(again.hearths, save.hearths);
}

/// A freshly built v36 save round-trips its hearth section exactly.
#[test]
fn hearth_state_round_trips_through_save_bytes() {
    let save = hearth_scene();
    let back = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(back.hearths, save.hearths);
}

/// The v34 fixture's specs and bulks stood alone (no hearth state was
/// ever live-persisted): it reads with an empty hearth list and
/// otherwise intact — today's rebuild-from-matter behaviour.
#[test]
fn the_version_34_fixture_reads_with_no_hearth_state() {
    let save = super::decoded::reads_as_before("v34_g3_world");
    assert!(save.hearths.is_empty(), "old saves gain no hearth state");
}

#[test]
#[ignore = "slow: writes the version 36 fixture; tool run by hand only on a format change"]
fn write_v36_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v36_g3_world.bin"
    );
    std::fs::write(path, hearth_scene().to_bytes()).unwrap();
    // Its decoded reference is written with the rest by
    // `decoded::write_decoded_references` (the format changed, so every
    // reference renews — the stamp alone for the older fixtures).
    let reference = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v36_g3_world.decoded.bin"
    );
    std::fs::write(reference, hearth_scene().to_bytes()).unwrap();
}
