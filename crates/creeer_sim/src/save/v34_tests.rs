//! Version 34's fixture (alloy composition on solids, G3.2 S6; entered as
//! 33 on the branch, renumbered at merge above GS-7's bond-field 33): each `SOLI`
//! spec trails its alloy constituent fractions and the cooling rate recorded
//! at its freezing, so a born casting's law re-synthesises identically after
//! a save round trip. The v32 fixture beside it proves the migration: its
//! specs carried no alloy and read with empty alloy at zero cooling rate —
//! today's single-material behaviour.

use super::Save;
use super::tests::scene;
use crate::solid::{FaceSurface, SolidBase, SolidBody};
use creeer_math::glam::DVec3;

/// The alloy the fixture's slab was born with: 90/10 copper/tin, frozen at a
/// sand-mould cooling rate.
fn fixture_alloy() -> Vec<(String, f64)> {
    vec![
        ("copper_c11000".to_owned(), 0.9),
        ("tin_white".to_owned(), 0.1),
    ]
}

/// The scene with one cast slab in `SOLI` (body 7).
fn cast_scene() -> Save {
    let mut save = scene();
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.2, 0.1, 0.025),
            surface: FaceSurface::Natural,
        },
        "Cu-Sn-10",
        8700.0,
        None,
    );
    solid.alloy = fixture_alloy();
    solid.cooling_rate_k_s = 3.25;
    save.solids.bodies = vec![(7, solid.spec())];
    save
}

/// Version 34 keeps the alloy: reading the fixture back finds the
/// composition and cooling rate, and re-saving reproduces its bytes.
#[test]
fn the_version_34_fixture_reads_as_it_was_saved() {
    let save = super::decoded::reads_as_before("v34_g3_world");
    let spec = save
        .solids
        .bodies
        .iter()
        .find(|(id, _)| *id == 7)
        .map(|(_, spec)| spec)
        .expect("the fixture's cast slab survives the read");
    assert_eq!(spec.alloy, fixture_alloy());
    assert!((spec.cooling_rate_k_s - 3.25).abs() < 1e-12);
    assert_eq!(super::VERSION, 39);
    let again = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(again.to_bytes(), save.to_bytes());
}

/// The v32 fixture's specs stored no alloy: they read with empty alloy and
/// zero cooling rate (single-material behaviour), otherwise intact.
#[test]
fn the_version_32_fixture_reads_with_empty_alloy() {
    let save = super::decoded::reads_as_before("v32_g3_world");
    let spec = save
        .solids
        .bodies
        .iter()
        .find(|(id, _)| *id == 7)
        .map(|(_, spec)| spec)
        .expect("the v32 marked slab survives");
    assert!(spec.alloy.is_empty(), "old saves gain no alloy");
    assert_eq!(spec.cooling_rate_k_s, 0.0);
}

#[test]
#[ignore = "slow: writes the version 34 fixture; tool run by hand only on a format change"]
fn write_v34_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v34_g3_world.bin"
    );
    std::fs::write(path, cast_scene().to_bytes()).unwrap();
    // Its decoded reference is written with the rest by
    // `decoded::write_decoded_references` (the format changed, so every
    // reference renews — the stamp alone for the older fixtures).
    let reference = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v34_g3_world.decoded.bin"
    );
    std::fs::write(reference, cast_scene().to_bytes()).unwrap();
}
