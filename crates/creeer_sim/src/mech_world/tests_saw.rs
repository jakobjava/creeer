//! Powered-contact saw tests moved here from `tests.rs` at the g3 merge: that
//! file is at the 400-line limit with this branch's degenerate-spec test, and
//! g3's W3-6 saw test arrived at the same insertion point.

use super::tests::ctx;
use super::*;
use creeer_math::glam::DVec3;

#[test]
fn saw_hit_carries_blade_power() {
    // T6: the hit's power is the shaft power its resisting torque absorbs,
    // `|omega|*14*radius` (W), at the speed the blade carried into the tick; a
    // blade below the cutting speed emits no hit at all.
    let radius = 0.18;
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::X, 0.04, 0.8);
    let saw = mw
        .attach_to_axle(
            axle,
            MechKind::Saw {
                radius,
                kerf: 0.004,
                pitch: 0.008,
                head_material: "steel_hardened".into(),
            },
            0.0,
        )
        .unwrap();
    let crank = mw
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    let probe = |position| BodyProbe {
        entity: 55,
        node: 0,
        position,
        velocity: DVec3::ZERO,
        mass: 5.0,
        radius: 0.12,
        is_timber: true,
    };
    // Below SAW_MIN_OMEGA an uncranked blade in timber emits nothing.
    c.bodies.push(probe(DVec3::ZERO));
    assert!(
        mw.step(&c, |_, _| None).saw_hits.is_empty(),
        "a slow blade does not cut"
    );
    c.cranks.push((crank, 1.0));
    c.bodies.clear();
    for _ in 0..120 {
        mw.step(&c, |_, _| None);
    }
    let omega0 = mw.part(saw).unwrap().speed;
    assert!(
        omega0.abs() >= SAW_MIN_OMEGA,
        "cranked blade spins past cutting speed: {omega0}"
    );
    c.bodies.push(probe(mw.part(saw).unwrap().world_pos));
    let out = mw.step(&c, |_, _| None);
    assert_eq!(out.saw_hits.len(), 1, "one engaged timber, one hit");
    let expected = omega0.abs() * 14.0 * radius;
    assert!(
        (out.saw_hits[0].power_w - expected).abs() < 1e-9 * expected.max(1.0),
        "blade power {} W = |omega|*14*R at omega {omega0}: {expected} W",
        out.saw_hits[0].power_w
    );
}
