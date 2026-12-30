//! Version 25 (fix-mech): the MECH section gains the mount node, belt loop
//! lengths and trailing element state. Split from mech_tests.rs (the
//! 400-line limit) at the g3 merge.

use super::mech_fixture_tests::part;
use super::{Save, SavedMech};
use crate::mech_world::{MechKind, MechPart, MountHost};
use creeer_math::glam::DVec3;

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
    for v in [
        p.angle, p.speed, p.torque, p.rope_out, p.tension, p.cam_lift,
    ] {
        w.f64(v);
    }
    w.put(&p.brake);
    w.u32(p.hooked.map(|(e, _)| e).unwrap_or(0));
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
    assert_eq!(
        host,
        MountHost::Entity(9, 0),
        "pre-25 mounts bolt to node 0"
    );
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
    // Written at today's version (39 since solid grain_origin + paint_seed;
    // the v25 additions are mount node, belt length, trailing state).
    let read25 = super::mech::mech_from(&super::mech::mech_bytes(&saved25), super::VERSION)
        .expect("the section loads");
    assert_eq!(read25, saved25, "keeps node, belt length and state");
    // Past the mech version (25), heat-state (26), bulk-phase (27), rotor
    // geometry (28), crank-pin/slider (29), hooked-node/cam-peak (30),
    // crown compounds (31), face marks (32), bond fields (33), alloy in
    // SOLI (34), GS-3 PEOP blade-byte drop (35), live hearth state in
    // HOTS (36), GS-13 MECH heads (37), GS-9 rooted trees (38), shavings in SOLI (40),
    // bench vices in VICE (41), contacts with their normals (42): writes 42.
    assert_eq!(
        super::VERSION,
        42,
        "this game writes past the mech versions"
    );
}
