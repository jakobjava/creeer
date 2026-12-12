//! Version 16: the mounted mechanical primitives (`crate::mech_world`).

use super::tests::parked_scene;
use super::*;
use crate::mech_world::{MechKind, MechPart, MountHost};
use creeer_math::glam::DVec3;

const V16: &[u8] = include_bytes!("fixtures/v16_g3_world.bin");
const V17: &[u8] = include_bytes!("fixtures/v17_g3_world.bin");
const V19G3: &[u8] = include_bytes!("fixtures/v19_g3_world.bin");
const V20: &[u8] = include_bytes!("fixtures/v20_g3_world.bin");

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
    winch.host = MountHost::Entity(5, 0);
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

/// One part in the pre-25 `MECH` record, in `put_part`'s field order but with
/// no mount-node field on an entity host (the g3 v16–v24 layout).
fn put_part_v24(w: &mut creeer_math::codec::Writer, p: &MechPart) {
    fn vec3(w: &mut creeer_math::codec::Writer, v: DVec3) {
        w.f64(v.x);
        w.f64(v.y);
        w.f64(v.z);
    }
    w.u32(p.id);
    match p.kind {
        MechKind::Axle { radius, length } => {
            w.u8(0);
            w.f64(radius);
            w.f64(length);
        }
        MechKind::Pulley { radius } => {
            w.u8(2);
            w.f64(radius);
        }
        _ => unreachable!("the hand-crafted v24 section carries axles and pulleys only"),
    }
    match p.host {
        MountHost::World => w.u8(0),
        MountHost::Entity(e, _) => {
            w.u8(1);
            w.u32(e);
        }
    }
    w.u32(p.axle.unwrap_or(0));
    vec3(w, p.local_pos);
    vec3(w, p.local_axis);
    w.f64(p.along);
    vec3(w, p.world_pos);
    vec3(w, p.world_axis);
    for v in [p.angle, p.speed, p.torque, p.rope_out, p.tension, p.cam_lift] {
        w.f64(v);
    }
    w.put(&p.brake);
    w.u32(p.hooked.unwrap_or(0));
}

/// REVIEW-2 item 1: a g3 v24 save and this branch's v25 mech format both
/// load. The v24 section below is hand-written in g3's layout (entity host
/// with no mount node, belt with no loop length, no trailing element
/// state): it must read with node 0, a belt length sized from the restored
/// span, and no element state. The same machine written at v25 round-trips
/// its node, its (span-distinct) belt length and its element state exactly.
#[test]
fn g3_v24_and_mech_v25_mech_sections_both_load() {
    use crate::mech_world::{ElemKey, ElemState};
    use creeer_math::codec::Writer;
    use creeer_mech::{Flow, Grip};

    // The committed g3 v24 fixture file loads as a whole save too.
    const V24: &[u8] = include_bytes!("fixtures/v24_g3_world.bin");
    let version = u32::from_le_bytes(V24[8..12].try_into().unwrap());
    assert_eq!(version, 24, "the fixture carries g3's version");
    assert!(Save::from_bytes(V24).is_ok(), "the g3 v24 save loads");

    let mut axle_a = part(
        1,
        MechKind::Axle {
            radius: 0.05,
            length: 0.8,
        },
    );
    axle_a.world_pos = DVec3::ZERO;
    let mut pulley_a = part(2, MechKind::Pulley { radius: 0.24 });
    pulley_a.host = MountHost::Entity(9, 0);
    pulley_a.axle = Some(1);
    pulley_a.world_pos = DVec3::ZERO;
    let mut axle_b = part(
        4,
        MechKind::Axle {
            radius: 0.05,
            length: 0.8,
        },
    );
    axle_b.world_pos = DVec3::new(1.5, 0.0, 0.0);
    let mut pulley_b = part(3, MechKind::Pulley { radius: 0.16 });
    pulley_b.axle = Some(4);
    pulley_b.world_pos = DVec3::new(1.5, 0.0, 0.0);
    let parts = vec![axle_a, pulley_a.clone(), pulley_b.clone(), axle_b];

    // g3's v24 layout, byte for byte: counts, parts, belts (no length),
    // counters, revision — and nothing trailing.
    let mut w = Writer::new();
    w.varint(parts.len() as u64);
    for p in &parts {
        put_part_v24(&mut w, p);
    }
    w.varint(1);
    w.u32(7); // belt id
    w.u32(2);
    w.u32(3);
    w.f64(420.0); // pretension
    w.f64(0.45); // mu
    w.put(&false); // slipping
    w.u32(5); // next_id
    w.u32(8); // next_belt
    w.u64(41); // revision
    let v24 = super::mech::mech_from(&w.finish(), 24).expect("the g3 v24 section loads");
    let host = v24
        .parts
        .iter()
        .find(|p| p.id == 2)
        .expect("pulley a survives")
        .host;
    assert_eq!(host, MountHost::Entity(9, 0), "pre-25 mounts bolt to node 0");
    let span_len = crate::mech_world::belt_loop_length(1.5, 0.24, 0.16);
    assert!(
        (v24.belts[0].length - span_len).abs() < 1e-12,
        "pre-25 belt sizes from the span: {} vs {span_len}",
        v24.belts[0].length
    );
    assert!(v24.elem_state.is_empty(), "pre-25 sections trail no state");

    // The same machine at v25: node 3, a belt length the span would not
    // give, and one element's live state — all preserved exactly.
    let mut pulley_a25 = pulley_a;
    pulley_a25.host = MountHost::Entity(9, 3);
    let state = ElemState {
        key: ElemKey::Shaft(1, 4),
        twist: 0.05,
        carried: 180.0,
        grip: Grip::Meshed(1),
        flow: Flow::Forward,
    };
    let saved25 = SavedMech {
        parts: vec![parts[0].clone(), pulley_a25, pulley_b, parts[3].clone()],
        belts: vec![crate::mech_world::BeltLink {
            id: 7,
            a: 2,
            b: 3,
            pretension: 420.0,
            mu: 0.45,
            slipping: false,
            length: span_len + 0.37,
        }],
        next_id: 5,
        next_belt: 8,
        revision: 41,
        elem_state: vec![state],
    };
    let read25 =
        super::mech::mech_from(&super::mech::mech_bytes(&saved25), 25).expect("the v25 section loads");
    assert_eq!(read25, saved25, "v25 keeps node, belt length and state");
    assert_eq!(super::VERSION, 25, "this game writes the mech version");
}

