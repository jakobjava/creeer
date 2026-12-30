//! Manifold warm-start bucket tests (split from manifold.rs for the file-length gate).

use super::*;
use crate::world::Body;
use crate::world::contact::law::Hertz;
use crate::world::shape::Shape;
use std::collections::HashMap;

/// Two manifold points 3 mm apart fall in one 1 cm warm-start bucket: the stored
/// force is seeded once between them (not in full into each), and write-back sums
/// what they carry into one bucket entry (not last-point-wins).
#[test]
fn warm_start_force_is_seeded_once_per_key_bucket() {
    let contact = |x: f64| {
        crate::world::contact::Contact::new(
            Side::Node {
                member: 0,
                node: 0,
                local: DVec3::new(x, 0.0, 0.0),
            },
            Side::Fixed(DVec3::ZERO),
            DVec3::Y,
            0.0,
            Law::Hertz(Hertz::new(75.0e9, 1.0)),
            0.5,
        )
    };
    let mut contacts = Contacts::new(
        vec![contact(0.001), contact(0.004)],
        Vec::new(),
        Vec::new(),
        (None, Vec::new()),
    );
    let body = Body::rigid(
        Shape::Box {
            half: DVec3::splat(0.5),
        },
        2.0,
        DVec3::ZERO,
        1.0 / 60.0,
    );
    let tb = vec![TgsBody::from_body(&body)];
    let h = 1.0 / 240.0;
    let mut warm_in: WarmMap = HashMap::new();
    warm_in.insert(
        (0, usize::MAX, [0, 0, 0], 0),
        (1000.0, DVec3::ZERO, DVec3::Y),
    );
    let cm = build(&tb, &contacts, &[0], &warm_in, h);
    assert_eq!(cm.len(), 2);
    let seeded: f64 = cm.normal.iter().map(|c| c.jn).sum();
    assert!(
        (seeded - 1000.0 * h).abs() < 1e-9,
        "seeded {seeded} Ns, the bucket force only once is {}",
        1000.0 * h
    );
    // Write-back: each point carrying 100 N writes one summed 200 N bucket entry.
    let mut cm = cm;
    for c in &mut cm.normal {
        c.jn = 100.0 * h;
    }
    let mut warm_out = Vec::new();
    write_back(&cm, &mut contacts, 1.0 / 60.0, h, &[0], &mut warm_out);
    assert_eq!(warm_out.len(), 1, "one entry per bucket: {warm_out:?}");
    assert!(
        (warm_out[0].1.0 - 200.0).abs() < 1e-9,
        "bucket force {}",
        warm_out[0].1.0
    );
}

/// A wedge just sawn off a blank in a vice, as played: 72 g, one edge of it between the face it was
/// sawn along and the end of that. It lies there. (What the two carried was one entry, and was
/// shared out evenly each step: it was squeezed with 1.2 MN after some seconds, and thrown.)
#[test]
fn a_wedge_between_two_faces_that_meet_is_not_squeezed_harder_and_harder() {
    let bytes = include_bytes!("wedge_in_its_cut.bin");
    let mut world = crate::world::World::from_bytes_of(bytes, 42).expect("a world");
    let was = world.bodies[1].structure.position[0];
    for _ in 0..600 {
        world.step();
        let carried = world.tgs_warm.values().map(|v| v.0).fold(0.0, f64::max);
        assert!(
            carried < 5.0,
            "a piece of 0.7 N is pressed with {carried} N"
        );
    }
    let went = (world.bodies[1].structure.position[0] - was).length();
    assert!(went < 1e-4, "it went {went} m");
    assert!(world.bodies[1].sleep.asleep, "it does not come to rest");
}

/// Two faces that meet where a body touches both carry their own: neither is begun with the other's.
#[test]
fn faces_that_meet_at_an_edge_carry_their_own() {
    let contact = |normal: DVec3| {
        crate::world::contact::Contact::new(
            Side::Node {
                member: 0,
                node: 0,
                local: DVec3::ZERO,
            },
            Side::Fixed(DVec3::ZERO),
            normal,
            0.0,
            Law::Hertz(Hertz::new(75.0e9, 1.0)),
            0.5,
        )
    };
    let mut contacts = Contacts::new(
        vec![contact(DVec3::Y), contact(DVec3::NEG_Y), contact(DVec3::X)],
        Vec::new(),
        Vec::new(),
        (None, Vec::new()),
    );
    let half = DVec3::splat(0.5);
    let body = Body::rigid(Shape::Box { half }, 2.0, DVec3::ZERO, 1.0 / 60.0);
    let tb = vec![TgsBody::from_body(&body)];
    let h = 1.0 / 240.0;
    let mut cm = build(&tb, &contacts, &[0], &HashMap::new(), h);
    for (c, force) in cm.normal.iter_mut().zip([30.0, 10.0, 5.0]) {
        c.jn = force * h;
    }
    let mut out = Vec::new();
    write_back(&cm, &mut contacts, 1.0 / 60.0, h, &[0], &mut out);
    assert_eq!(out.len(), 3, "one entry per face: {out:?}");
    let warm: WarmMap = out.into_iter().collect();
    let cm = build(&tb, &contacts, &[0], &warm, h);
    for (c, force) in cm.normal.iter().zip([30.0, 10.0, 5.0]) {
        assert!((c.jn - force * h).abs() < 1e-12, "{} Ns", c.jn);
    }
}
