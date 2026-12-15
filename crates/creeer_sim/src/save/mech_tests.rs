//! Version 16: the mounted mechanical primitives (`crate::mech_world`).

use super::tests::parked_scene;
use super::*;
use crate::mech_world::{MechKind, MechPart, MountHost, RotorGeom};
use creeer_math::glam::DVec3;

const V16: &[u8] = include_bytes!("fixtures/v16_g3_world.bin");
const V17: &[u8] = include_bytes!("fixtures/v17_g3_world.bin");
const V19G3: &[u8] = include_bytes!("fixtures/v19_g3_world.bin");
const V20: &[u8] = include_bytes!("fixtures/v20_g3_world.bin");

pub(super) fn part(id: u32, kind: MechKind) -> MechPart {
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
        cam_peak: 0.0,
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
    winch.host = MountHost::Entity(5, 0);
    winch.axle = Some(6);
    winch.along = 0.2;
    winch.rope_out = 2.75;
    winch.hooked = Some((1, 0));
    winch.tension = 340.0;
    let mut saw = part(
        10,
        MechKind::Saw {
            radius: 0.28,
            kerf: 0.004,
            pitch: 0.008,
            head_material: "steel_hardened".into(),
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
            head_material: "steel_hardened".into(),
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
            rotor: RotorGeom::Sail,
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
            // The fixture belts predate the length field: it sizes from the span
            // between pulleys 4 (x=4, r=0.24) and 11 (x=11, r=0.16) at decode.
            length: 2.0 * 7.0 + std::f64::consts::PI * (0.24 + 0.16),
        }],
        next_id: 13,
        next_belt: 4,
        revision: 41,
        elem_state: Vec::new(),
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

#[test]
#[ignore = "writes the version 20 fixture (the v19 scene plus one solid carrying an external bond)"]
fn write_v20_fixture() {
    use crate::solid::{Bond, BondEnd, FaceSurface, SolidBase, SolidBody};
    let mut save = Save::from_bytes(V19G3).expect("v19 reads");
    let id = save.entities.first().expect("a body to carry the solid").0;
    let mut spec = SolidBody::from_base(
        SolidBase::Box {
            half: DVec3::splat(0.1),
            surface: FaceSurface::CutWood,
        },
        "spruce_green",
        800.0,
        Some(DVec3::Z),
    )
    .spec();
    spec.external = vec![Bond {
        a: BondEnd::Cell(0),
        b: BondEnd::Ground,
        area: 0.02,
        normal: DVec3::NEG_Z,
        centroid: DVec3::new(0.0, 0.0, -1.0),
        t_peak: 30e6,
        g_c: 9_000.0,
        damage: 0.0,
        slip: DVec3::ZERO,
        a_at: DVec3::new(0.0, 0.0, -1.0),
        b_at: DVec3::new(0.0, 0.0, -1.0),
        carried_kg: 0.0,
        drag_area: 0.0,
    }];
    save.solids.bodies.push((id, spec));
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/save/fixtures/v20_g3_world.bin"
    );
    std::fs::write(path, save.to_bytes()).unwrap();
}

/// Version 20 (ADR-0059): as 19, each `SOLI` spec gains trailing external
/// bonds. This fixture's SOLI section actually carries one (a root bond to
/// the ground), so the versioned decode path is exercised for real — an
/// empty-SOLI fixture would prove nothing. Pre-20 fixtures (v18, and g3's
/// v19 in `v19_tests`) still read through the same reader.
#[test]
fn the_version_20_fixture_keeps_its_external_bonds() {
    use crate::solid::BondEnd;
    let save = super::decoded::reads_as_before("v20_g3_world");
    let bonded: Vec<_> = save
        .solids
        .bodies
        .iter()
        .filter(|(_, s)| !s.external.is_empty())
        .collect();
    assert!(
        save.solids
            .standing
            .iter()
            .all(|(_, s)| s.external.is_empty()),
        "the fixture's bond rides a dynamic body, not a standing stem"
    );
    assert_eq!(
        bonded.len(),
        1,
        "exactly one solid carries an external bond"
    );
    let bond = &bonded[0].1.external[0];
    assert_eq!(bond.a, BondEnd::Cell(0));
    assert_eq!(bond.b, BondEnd::Ground);
    assert!((bond.area - 0.02).abs() < 1e-12, "area {}", bond.area);
    assert_eq!(bond.t_peak, 30e6);
    assert_eq!(bond.g_c, 9_000.0);
    for cut in [V20.len() - 1, V20.len() - 60] {
        assert!(Save::from_bytes(&V20[..cut]).is_err(), "cut at {cut}");
    }
}

/// Version 28 (g3-rotor-flow, renumbered from the branch's 27 at merge): a
/// pocket wheel's rotor geometry survives the
/// MECH section byte for byte, and a version 26 section (no rotor field)
/// reads its rotors as sails, as every rotor then was.
#[test]
fn pocket_rotor_geometry_round_trips_from_version_28() {
    let pocket = part(
        2,
        MechKind::Blades {
            count: 4,
            length: 2.0,
            chord: 0.6,
            pitch: 0.0,
            rotor: RotorGeom::Pocket {
                pockets: 24,
                pocket_volume: 0.12,
                spill_angle: 0.45,
            },
        },
    );
    let saved = SavedMech {
        parts: vec![pocket.clone()],
        ..SavedMech::default()
    };
    let bytes = super::mech::mech_bytes(&saved);
    // Written at today's version (30 since audit-mech; the pocket geometry
    // itself entered at 28): reads back exactly, and a v26 reader refuses
    // the longer record rather than misreading it.
    let read = super::mech::mech_from(&bytes, super::VERSION).expect("the section loads");
    assert_eq!(read, saved, "pocket geometry kept exactly");
    assert!(
        super::mech::mech_from(&bytes, 26).is_err(),
        "a v26 reader refuses the longer record rather than misreading it"
    );
}

/// Audit save-net m3: a `MECH` section holding only counters/state (every
/// part dismantled) must survive `Save::to_bytes`/`from_bytes` — the section
/// is written iff `is_empty` is false, so every field of `SavedMech` must
/// feed the predicate.
fn mech_round_trip(mech: SavedMech) -> SavedMech {
    let mut save = parked_scene();
    save.mech = mech;
    Save::from_bytes(&save.to_bytes()).unwrap().mech
}

#[test]
fn a_mech_section_with_only_id_counter_and_revision_round_trips() {
    let mech = SavedMech {
        next_id: 9,
        revision: 41,
        ..SavedMech::default()
    };
    assert_eq!(mech_round_trip(mech.clone()), mech);
}

#[test]
fn a_mech_section_with_only_next_id_round_trips() {
    let mech = SavedMech {
        next_id: 9,
        ..SavedMech::default()
    };
    assert_eq!(mech_round_trip(mech.clone()), mech);
}

#[test]
fn a_mech_section_with_only_revision_round_trips() {
    let mech = SavedMech {
        revision: 41,
        ..SavedMech::default()
    };
    assert_eq!(mech_round_trip(mech.clone()), mech);
}

#[test]
fn a_mech_section_with_only_next_belt_round_trips() {
    let mech = SavedMech {
        next_belt: 4,
        ..SavedMech::default()
    };
    assert_eq!(mech_round_trip(mech.clone()), mech);
}

#[test]
fn a_mech_section_with_only_elem_state_round_trips() {
    use crate::mech_world::{ElemKey, ElemState};
    use creeer_mech::{Flow, Grip};
    let mech = SavedMech {
        elem_state: vec![ElemState {
            key: ElemKey::Shaft(1, 4),
            twist: 0.05,
            carried: 180.0,
            grip: Grip::Meshed(1),
            flow: Flow::Forward,
        }],
        ..SavedMech::default()
    };
    assert_eq!(mech_round_trip(mech.clone()), mech);
}

#[test]
fn an_all_default_mech_section_still_round_trips_empty() {
    assert!(SavedMech::default().is_empty());
    assert_eq!(mech_round_trip(SavedMech::default()), SavedMech::default());
}
