//! Version 23's fixture: a world whose fixed geometry carries a cylinder static (a
//! standing trunk's round segment, WRLD tag 3 — failing-tests' change, renumbered from
//! its own 22 to 23 on merge with W3-4's 22), so reading tag 3 back is pinned.

use super::Save;
use super::tests::scene;
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::shape::StaticShape;

/// The scene with one trunk segment laid as fixed geometry (version 23: cylinder
/// statics in `WRLD`, alongside the plane the scene already carries).
fn cylinder_scene() -> Save {
    let mut save = scene();
    save.world.statics.push(StaticShape::Cylinder {
        center: DVec3::new(1.0, 3.0, 0.0),
        rotation: DQuat::IDENTITY,
        radius: 0.131,
        length: 0.5,
    });
    save
}

/// Version 23 keeps the cylinder static: reading the fixture back finds it (tag 3,
/// its radius and length), and re-saving it reproduces its bytes.
#[test]
fn the_version_23_fixture_reads_as_it_was_saved() {
    let save = super::decoded::reads_as_before("v23_g3_world");
    let found = save.world.statics.iter().any(|s| {
        matches!(s, StaticShape::Cylinder { radius, length, .. } if (*radius - 0.131).abs() < 1e-12 && (*length - 0.5).abs() < 1e-12)
    });
    assert!(found, "the fixture's cylinder static survives the read");
    let again = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(again.to_bytes(), save.to_bytes());
}

#[test]
#[ignore = "slow: writes the version 23 fixture; tool run by hand only on a format change — overwrites the committed fixture bytes"]
fn write_v23_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v23_g3_world.bin"
    );
    std::fs::write(path, cylinder_scene().to_bytes()).unwrap();
}
