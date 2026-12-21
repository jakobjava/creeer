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
    warm_in.insert((0, usize::MAX, [0, 0, 0]), (1000.0, DVec3::ZERO));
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
