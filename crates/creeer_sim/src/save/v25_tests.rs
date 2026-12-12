//! Version 25's fixture (G3.2 steps 0-1): each `SOLI` spec trails its heat
//! state, so a hot solid comes back hot. The v24 fixture beside it proves
//! the migration: its specs carried no heat and read cold.

use super::Save;
use super::solids::{SavedPartSolid, SavedProfile};
use super::tests::scene;
use crate::heat_state::SolidHeat;
use crate::solid::{FaceSurface, SolidBase, SolidBody};
use creeer_math::glam::DVec3;

/// The heat state the fixture's part solid carries (a charcoal lump fresh
/// from a warm bed: surface 900 K, core 500 K, stored moisture, carbonised).
fn fixture_heat() -> SolidHeat {
    SolidHeat {
        surface_k: 900.0,
        core_k: 500.0,
        moisture_dry: 0.10,
        charred: 0.84,
    }
}

/// The scene with one built structure's hot part solid in `SOLI`.
fn hot_scene() -> Save {
    let mut save = scene();
    let mut solid = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::new(0.075, 0.025, 1.0),
            surface: FaceSurface::CutWood,
        },
        "charcoal_wood",
        160.0,
        Some(DVec3::Z),
    );
    solid.heat = fixture_heat();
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

/// Version 25 keeps the heat state: reading the fixture back finds it and
/// re-saving reproduces its bytes.
#[test]
fn the_version_25_fixture_reads_as_it_was_saved() {
    let save = super::decoded::reads_as_before("v25_g3_world");
    let found = save
        .solids
        .parts
        .iter()
        .find(|(id, _)| *id == 7)
        .and_then(|(_, parts)| parts.first());
    let part = found.expect("the fixture's part solid survives the read");
    assert_eq!(part.spec.heat, fixture_heat());
    let again = Save::from_bytes(&save.to_bytes()).unwrap();
    assert_eq!(again.to_bytes(), save.to_bytes());
}

/// The v24 fixture's specs stored no heat: they read cold and dry (nothing
/// before G3.2 was ever hot), and its part solid is otherwise intact.
#[test]
fn the_version_24_fixture_reads_cold() {
    let save = super::decoded::reads_as_before("v24_g3_world");
    let part = save
        .solids
        .parts
        .iter()
        .find(|(id, _)| *id == 7)
        .and_then(|(_, parts)| parts.first())
        .expect("the v24 part solid survives");
    assert_eq!(part.spec.heat, SolidHeat::cold());
}

#[test]
#[ignore = "slow: writes the version 25 fixture; tool run by hand only on a format change"]
fn write_v25_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v25_g3_world.bin"
    );
    std::fs::write(path, hot_scene().to_bytes()).unwrap();
}
