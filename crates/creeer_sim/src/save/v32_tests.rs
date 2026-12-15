//! Version 32's fixture (marks on solids): each `SOLI` spec trails its
//! face marks, so a marked slab comes back marked. The v26 fixture
//! beside it proves the migration: its specs carried no marks and read
//! with empty marks, never fabricated ones.

use super::Save;
use super::tests::scene;
use crate::solid::{FaceSurface, MARK_CHALK, MARK_LINE, MARK_PRICK, Mark, SolidBase, SolidBody};
use creeer_math::glam::DVec3;

/// The marks the fixture's slab carries: a scribe line, an awl prick
/// and a chalk line (all three styles) along its top face (z = 25 mm).
fn fixture_marks() -> Vec<Mark> {
    let on_top = |x: f64, y: f64| DVec3::new(x, y, 0.025);
    vec![
        Mark {
            a: on_top(-0.15, 0.0),
            b: on_top(-0.05, 0.0),
            style: MARK_LINE,
        },
        Mark {
            a: on_top(0.0, 0.05),
            b: on_top(0.0, 0.05),
            style: MARK_PRICK,
        },
        Mark {
            a: on_top(0.05, -0.05),
            b: on_top(0.15, -0.05),
            style: MARK_CHALK,
        },
    ]
}

/// The scene with one marked slab in `SOLI` (body 7).
fn marked_scene() -> Save {
    let mut save = scene();
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.1, 0.025),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        800.0,
        Some(DVec3::X),
    );
    for mark in fixture_marks() {
        assert!(solid.lay_mark(mark.a, mark.b, mark.style));
    }
    save.solids.bodies = vec![(7, solid.spec())];
    save
}

/// Version 32 keeps the marks: reading the fixture back finds all three
/// styles, and re-saving reproduces its bytes.
#[test]
fn the_version_32_fixture_reads_as_it_was_saved() {
    let save = super::decoded::reads_as_before("v32_g3_world");
    let spec = save
        .solids
        .bodies
        .iter()
        .find(|(id, _)| *id == 7)
        .map(|(_, spec)| spec)
        .expect("the fixture's marked slab survives the read");
    assert_eq!(spec.marks, fixture_marks());
    assert_eq!(super::VERSION, 32);
    let again = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(again.to_bytes(), save.to_bytes());
}

/// The v26 fixture's specs stored no marks: they read with empty marks
/// (nothing before v32 was ever marked), otherwise intact.
#[test]
fn the_version_26_fixture_reads_with_empty_marks() {
    let save = super::decoded::reads_as_before("v26_g3_world");
    let part = save
        .solids
        .parts
        .iter()
        .find(|(id, _)| *id == 7)
        .and_then(|(_, parts)| parts.first())
        .expect("the v26 part solid survives");
    assert!(part.spec.marks.is_empty(), "old saves gain no marks");
}

#[test]
#[ignore = "slow: writes the version 32 fixture; tool run by hand only on a format change"]
fn write_v32_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v32_g3_world.bin"
    );
    std::fs::write(path, marked_scene().to_bytes()).unwrap();
    // Its decoded reference is written with the rest by
    // `decoded::write_decoded_references` (the format changed, so every
    // reference renews — the stamp alone for the older fixtures).
    let reference = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v32_g3_world.decoded.bin"
    );
    std::fs::write(reference, marked_scene().to_bytes()).unwrap();
}
