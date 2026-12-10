//! Version 16: the mounted mechanical primitives (`crate::mech_world`).

use super::tests::parked_scene;
use super::*;
use crate::mech_world::{MechKind, MechPart, MountHost};
use creeer_math::glam::DVec3;

const V16: &[u8] = include_bytes!("fixtures/v16_g3_world.bin");
const V17: &[u8] = include_bytes!("fixtures/v17_g3_world.bin");
const V18: &[u8] = include_bytes!("fixtures/v18_g3_world.bin");

fn part(id: u32, kind: MechKind) -> MechPart {
    MechPart {
        id,
        kind,
        host: MountHost::World,
        axle: None,
        local_pos: DVec3::new(id as f64, 1.5, -2.0),
        local_axis: DVec3::X,
        along: 0.0,
        world_pos: DVec3::new(id as f64, 1.5, -2.0),
        world_axis: DVec3::X,
        angle: 0.25 * id as f64,
        speed: -3.5,
        torque: 12.0,
        brake: id.is_multiple_of(2),
        rope_out: 0.0,
        hooked: None,
        tension: 0.0,
        cam_lift: 0.0,
    }
}

/// The parked scene with a drivetrain on it: a wind shaft (axle, blades, pulley), a geared
/// saw arbor (gear, pulley, saw) belted to it, a crank, an entity-mounted winch hooked to a
/// load, and a cam — live spin, a brake set, a rope out.
fn mech_scene() -> Save {
    let mut save = parked_scene();
    let mut winch = part(
        7,
        MechKind::Winch {
            radius: 0.12,
            max_rope: 6.0,
        },
    );
    winch.host = MountHost::Entity(5);
    winch.axle = Some(6);
    winch.along = 0.2;
    winch.rope_out = 2.75;
    winch.hooked = Some(1);
    winch.tension = 340.0;
    let mut saw = part(
        10,
        MechKind::Saw {
            radius: 0.28,
            kerf: 0.004,
        },
    );
    saw.axle = Some(9);
    saw.along = -0.24;
    let mut cam = part(
        12,
        MechKind::Cam {
            lift: 0.34,
            hammer_mass: 15.0,
            arm_len: 0.72,
        },
    );
    cam.axle = Some(9);
    cam.cam_lift = 0.8;
    let mut gear = part(
        3,
        MechKind::Gear {
            radius: 0.12,
            teeth: 12,
        },
    );
    gear.axle = Some(1);
    gear.along = 0.28;
    let mut pulley_a = part(4, MechKind::Pulley { radius: 0.24 });
    pulley_a.axle = Some(1);
    let mut blades = part(
        2,
        MechKind::Blades {
            count: 4,
            length: 1.55,
            chord: 0.32,
            pitch: 0.42,
        },
    );
    blades.axle = Some(1);
    blades.along = -0.46;
    let mut crank = part(5, MechKind::Crank { arm_radius: 0.32 });
    crank.axle = Some(6);
    let mut pulley_b = part(11, MechKind::Pulley { radius: 0.16 });
    pulley_b.axle = Some(9);
    save.mech = SavedMech {
        parts: vec![
            part(
                1,
                MechKind::Axle {
                    radius: 0.06,
                    length: 1.1,
                },
            ),
            part(
                6,
                MechKind::Axle {
                    radius: 0.05,
                    length: 0.9,
                },
            ),
            part(
                9,
                MechKind::Axle {
                    radius: 0.04,
                    length: 0.95,
                },
            ),
            blades,
            gear,
            pulley_a,
            crank,
            winch,
            pulley_b,
            saw,
            cam,
        ],
        belts: vec![crate::mech_world::BeltLink {
            id: 3,
            a: 4,
            b: 11,
            pretension: 420.0,
            mu: 0.45,
            slipping: true,
        }],
        next_id: 13,
        next_belt: 4,
        revision: 41,
    };
    save
}

#[test]
#[ignore = "writes the version 16 fixture"]
fn write_v16_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v16_g3_world.bin"
    );
    std::fs::write(path, mech_scene().to_bytes()).unwrap();
}

#[test]
fn the_version_16_fixture_keeps_its_mech_parts() {
    let save = super::decoded::reads_as_before("v16_g3_world");
    assert_eq!(save.mech, mech_scene().mech);
    // Damaged in its mech section: refused.
    for cut in [V16.len() - 1, V16.len() - 60] {
        assert!(Save::from_bytes(&V16[..cut]).is_err(), "cut at {cut}");
    }
}

#[test]
#[ignore = "writes the version 17 fixture"]
fn write_v17_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v17_g3_world.bin"
    );
    std::fs::write(path, mech_scene().to_bytes()).unwrap();
}

#[test]
#[ignore = "writes the version 19 fixture (the v18 scene re-saved at v19)"]
fn write_v19_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v19_g3_world.bin"
    );
    let save = Save::from_bytes(V18).expect("v18 reads");
    std::fs::write(path, save.to_bytes()).unwrap();
}

/// Version 19 (ADR-00XX): as 18, each `SOLI` spec gaining trailing external
/// bonds. The v18 fixture above still reads (external empty, its reference
/// re-saved in today's format); this one pins a save as v19 writes it —
/// the same scene, solids included.
#[test]
fn the_version_19_fixture_keeps_its_solids() {
    let save = super::decoded::reads_as_before("v19_g3_world");
    let v18 = Save::from_bytes(V18).expect("v18 reads");
    assert_eq!(save.solids, v18.solids);
    assert!(
        save.solids
            .bodies
            .iter()
            .all(|(_, s)| s.external.is_empty())
            && save
                .solids
                .standing
                .iter()
                .all(|(_, s)| s.external.is_empty()),
        "the v18 scene stored no external bonds"
    );
}

/// Version 17 (ADR-0052): as 16, written after the `SolidCut::Plane`
/// extent encoding change. The v16 fixture above still reads (its
/// reference is re-saved in today's format); this one pins a save as
/// v17 writes it.
#[test]
fn the_version_17_fixture_keeps_its_mech_parts() {
    let save = super::decoded::reads_as_before("v17_g3_world");
    assert_eq!(save.mech, mech_scene().mech);
    for cut in [V17.len() - 1, V17.len() - 60] {
        assert!(Save::from_bytes(&V17[..cut]).is_err(), "cut at {cut}");
    }
}
