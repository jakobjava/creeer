//! Version 24's fixture (W3-10 `beam-cut`): `SOLI` trails each built
//! structure's part solids, so a notched built member keeps its notch.

use super::Save;
use super::solids::{SavedPartSolid, SavedProfile};
use super::tests::scene;
use creeer_math::glam::DVec3;
use crate::solid::{FaceSurface, SolidBase, SolidBody};

/// The scene with one built structure's part solid in `SOLI` (a 2 m
/// 150x50 mm board part, mid-way through its elements).
fn part_scene() -> Save {
    let mut save = scene();
    let solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.075, 0.025, 1.0),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    );
    save.solids.parts = vec![(
        7,
        vec![SavedPartSolid {
            spec: solid.spec(),
            elements: vec![0, 1],
            origin_z: 0.0,
            length: 2.0,
            profile: SavedProfile::Board {
                width: 0.15,
                depth: 0.05,
            },
        }],
    )];
    save
}

/// Version 24 keeps the part solid: reading the fixture back finds it
/// (entity, elements, profile) and re-saving reproduces its bytes.
#[test]
fn the_version_24_fixture_reads_as_it_was_saved() {
    let save = super::decoded::reads_as_before("v24_g3_world");
    let found = save
        .solids
        .parts
        .iter()
        .find(|(id, _)| *id == 7)
        .and_then(|(_, parts)| parts.first());
    let part = found.expect("the fixture's part solid survives the read");
    assert_eq!(part.elements, vec![0, 1]);
    assert_eq!(
        part.profile,
        SavedProfile::Board {
            width: 0.15,
            depth: 0.05
        }
    );
    let again = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(again.to_bytes(), save.to_bytes());
}

#[test]
#[ignore = "slow: writes the version 24 fixture; tool run by hand only on a format change"]
fn write_v24_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v24_g3_world.bin"
    );
    std::fs::write(path, part_scene().to_bytes()).unwrap();
}
