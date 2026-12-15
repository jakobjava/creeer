//! Version 30's fixture (audit-mech m4/M1; above gate-mount's 29): each
//! `MECH` part trails its winch's hooked structure node and its cam's peak
//! lift since the last drop. The fixture's winch is hooked to joint 3 of
//! its load (not joint 0) and its cam sits mid-lift with peak 0.85 held.

use super::mech_fixture_tests::part;
use super::tests::parked_scene;
use super::{Save, SavedMech};
use crate::mech_world::{MechKind, MountHost};

/// The fixture scene: the parked scene with a winch shaft (axle, winch
/// hooked at joint 3, cam mid-lift).
fn hooked_scene() -> Save {
    let mut save = parked_scene();
    let mut shaft = part(
        6,
        MechKind::Axle {
            radius: 0.05,
            length: 0.9,
        },
    );
    shaft.speed = 4.5;
    let mut winch = part(
        7,
        MechKind::Winch {
            radius: 0.12,
            max_rope: 6.0,
        },
    );
    winch.host = MountHost::Entity(5, 2);
    winch.axle = Some(6);
    winch.along = 0.2;
    winch.rope_out = 2.75;
    winch.hooked = Some((1, 3));
    winch.tension = 340.0;
    let mut cam = part(
        8,
        MechKind::Cam {
            lift: 0.34,
            hammer_mass: 15.0,
            arm_len: 0.72,
            head_material: "steel_hardened".into(),
        },
    );
    cam.axle = Some(6);
    cam.cam_lift = 0.8;
    cam.cam_peak = 0.85;
    save.mech = SavedMech {
        parts: vec![shaft, winch, cam],
        belts: Vec::new(),
        next_id: 9,
        next_belt: 1,
        revision: 3,
        elem_state: Vec::new(),
    };
    save
}

/// Version 30 keeps the hooked joint and the cam peak: the winch's rope
/// stays tied to joint 3 across a save, and the cam remembers the height
/// its next strike is paid from.
#[test]
fn the_version_30_fixture_keeps_its_hooked_joint_and_cam_peak() {
    let save = super::decoded::reads_as_before("v30_g3_world");
    assert_eq!(save.mech, hooked_scene().mech);
    let winch = save
        .mech
        .parts
        .iter()
        .find(|p| p.id == 7)
        .expect("the fixture's winch survives");
    assert_eq!(winch.hooked, Some((1, 3)), "hooked joint kept, not joint 0");
    assert_eq!(winch.host, MountHost::Entity(5, 2));
    let cam = save
        .mech
        .parts
        .iter()
        .find(|p| p.id == 8)
        .expect("the fixture's cam survives");
    assert!(
        (cam.cam_peak - 0.85).abs() < 1e-12,
        "cam peak {} kept",
        cam.cam_peak
    );
    assert_eq!(super::VERSION, 37);
}

#[test]
#[ignore = "slow: writes the version 30 fixture; tool run by hand only on a format change"]
fn write_v30_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v30_g3_world.bin"
    );
    std::fs::write(path, hooked_scene().to_bytes()).unwrap();
    // Its decoded reference is written with the rest by
    // `decoded::write_decoded_references` (the format changed, so every
    // reference renews — the stamp alone for the older fixtures).
    let reference = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v30_g3_world.decoded.bin"
    );
    std::fs::write(reference, hooked_scene().to_bytes()).unwrap();
}
