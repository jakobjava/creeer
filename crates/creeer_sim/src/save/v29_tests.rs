//! Version 29's fixture (g3-gate-mount; entered as v27 on the branch above
//! g3's 26, renumbered 29 at merge above pool v27 / rotor v28): the `MECH` section gains the
//! crank-slider mounting datum — a `CrankPin` kind (tag 8), a `Slider`
//! kind (tag 9) and trailing crank-slider element state (tag 5). The
//! fixture's machine sits mid-stroke: crank angle θ = 0.9 rad, slider
//! translation u = x(0.9) − L derived from it, exactly as a running
//! machine saves (angle is state, translation derives).

use super::mech_fixture_tests::part;
use super::tests::parked_scene;
use super::{Save, SavedMech};
use crate::mech_world::{ElemKey, ElemState, MechKind, MountHost};
use creeer_math::glam::DVec3;
use creeer_mech::{Flow, Grip};

const R: f64 = 0.22;
const L: f64 = 1.2;

/// x(θ)/dx/dθ for the fixture's geometry (research g3-sawmill §1.5).
fn analytic_x(theta: f64) -> f64 {
    let (s, c) = creeer_math::det::sin_cos(theta);
    R * c + (L * L - R * R * s * s).sqrt()
}

/// The fixture scene: the parked scene with a crank shaft (axle, crank pin,
/// hand crank) driving a slider frame mid-stroke.
fn gate_scene() -> Save {
    let mut save = parked_scene();
    let theta = 0.9;
    let mut shaft = part(
        1,
        MechKind::Axle {
            radius: 0.04,
            length: 0.8,
        },
    );
    shaft.angle = theta;
    shaft.speed = 10.5;
    let mut pin = part(2, MechKind::CrankPin { offset: R });
    pin.axle = Some(1);
    pin.along = 0.2;
    pin.angle = theta;
    pin.speed = 10.5;
    let mut crank = part(3, MechKind::Crank { arm_radius: 0.30 });
    crank.axle = Some(1);
    crank.along = 0.3;
    crank.angle = theta;
    crank.speed = 10.5;
    let mut slider = part(
        4,
        MechKind::Slider {
            mass: 45.0,
            pitman_len: L,
        },
    );
    slider.host = MountHost::Entity(5, 0);
    slider.local_pos = DVec3::new(0.0, L, 0.2);
    slider.local_axis = DVec3::Y;
    slider.world_pos = DVec3::new(0.0, L, 0.2);
    slider.world_axis = DVec3::Y;
    // Mid-stroke translation, derived from the crank angle.
    slider.angle = analytic_x(theta) - L;
    slider.speed = -1.8;
    save.mech = SavedMech {
        parts: vec![shaft, pin, crank, slider],
        belts: Vec::new(),
        next_id: 5,
        next_belt: 1,
        revision: 7,
        elem_state: vec![ElemState {
            key: ElemKey::CrankSlider(1, 4),
            twist: 0.0,
            carried: 123.5,
            grip: Grip::Stuck,
            flow: Flow::Forward,
        }],
    };
    save
}

/// Version 29 keeps the crank-slider datum: pin offset, slider mass/pitman
/// and translation, and the pitman's element state.
#[test]
fn the_version_29_fixture_keeps_its_crank_slider_datum() {
    let save = super::decoded::reads_as_before("v29_g3_world");
    assert_eq!(save.mech, gate_scene().mech);
    let pin = save
        .mech
        .parts
        .iter()
        .find(|p| p.id == 2)
        .expect("the fixture's pin survives");
    assert_eq!(pin.kind, MechKind::CrankPin { offset: R });
    assert_eq!(pin.axle, Some(1));
    let slider = save
        .mech
        .parts
        .iter()
        .find(|p| p.id == 4)
        .expect("the fixture's slider survives");
    assert_eq!(
        slider.kind,
        MechKind::Slider {
            mass: 45.0,
            pitman_len: L
        }
    );
    assert!(
        (slider.angle - (analytic_x(0.9) - L)).abs() < 1e-12,
        "mid-stroke translation {}",
        slider.angle
    );
    assert_eq!(save.mech.elem_state.len(), 1);
    assert_eq!(save.mech.elem_state[0].key, ElemKey::CrankSlider(1, 4));
    assert_eq!(super::VERSION, 32, "v29 fixture reads at today's version");
}

#[test]
#[ignore = "slow: writes the version 29 fixture; tool run by hand only on a format change"]
fn write_v29_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v29_g3_world.bin"
    );
    std::fs::write(path, gate_scene().to_bytes()).unwrap();
    // Its decoded reference is written with the rest by
    // `decoded::write_decoded_references` (the format changed, so every
    // reference renews — the stamp alone for the older fixtures).
    let reference = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v29_g3_world.decoded.bin"
    );
    std::fs::write(reference, gate_scene().to_bytes()).unwrap();
}
