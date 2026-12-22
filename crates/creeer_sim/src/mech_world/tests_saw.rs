//! The powered blade's shaft (ADR-0126): the drag of what presses on it is dry friction, and
//! the work it reports is exactly what that drag took from the shaft.

use super::tests::ctx;
use super::*;
use creeer_math::glam::DVec3;

/// A blade and a hand crank on one axle: `(world, axle, blade, crank)`.
fn cranked_blade() -> (MechWorld, MechId, MechId, MechId) {
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::X, 0.04, 0.8);
    let kind = MechKind::Saw {
        radius: 0.18,
        kerf: 0.004,
        pitch: 0.008,
        head_material: "steel_hardened".into(),
    };
    let saw = mw.attach_to_axle(axle, kind, 0.0).unwrap();
    let crank = mw
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    (mw, axle, saw, crank)
}

fn drag(saw_id: MechId, torque: f64) -> SawDrag {
    SawDrag {
        saw_id,
        entity: 55,
        torque,
    }
}

#[test]
fn matter_near_a_blade_it_does_not_press_leaves_it_running() {
    // The blade once lost 14·R N·m to any body whose bounding ball came near.
    let run = |near: bool| {
        let (mut mw, _, saw, crank) = cranked_blade();
        let mut c = ctx(1.0 / 60.0);
        c.cranks.push((crank, 1.0));
        if near {
            c.bodies.push(BodyProbe {
                entity: 55,
                node: 0,
                position: DVec3::ZERO,
                velocity: DVec3::ZERO,
                mass: 5.0,
                radius: 0.12,
                workable: true,
            });
        }
        for _ in 0..120 {
            assert!(mw.step(&c, |_, _| None).saw_hits.is_empty());
        }
        mw.part(saw).unwrap().speed
    };
    assert_eq!(run(true).to_bits(), run(false).to_bits());
    assert!(run(true) > 8.0);
}

#[test]
fn the_work_reported_is_what_the_drag_took_from_the_shaft() {
    let (mut mw, _, saw, crank) = cranked_blade();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    for _ in 0..240 {
        mw.step(&c, |_, _| None);
    }
    let free = mw.part(saw).unwrap().speed;
    c.saw_drag.push(drag(saw, 6.0));
    let mut out = StepOutput::default();
    for _ in 0..240 {
        out = mw.step(&c, |_, _| None);
    }
    let loaded = mw.part(saw).unwrap().speed;
    assert!(
        loaded > 1.0 && loaded < free - 1.0,
        "6 N·m slows the blade from {free} to {loaded} rad/s"
    );
    assert_eq!(out.saw_hits.len(), 1);
    let power = out.saw_hits[0].power_w;
    assert!(
        (power - 6.0 * loaded).abs() < 1e-9 * power,
        "{power} W is 6 N·m at {loaded} rad/s"
    );
    // In balance the hand gives that and the bearings' loss, no less.
    let hand = crank_torque(0.30, loaded, 1.0) * loaded;
    assert!(hand >= power, "the hand gives {hand} W for {power} W");
}

#[test]
fn a_drag_beyond_the_hands_strength_holds_the_blade_and_never_turns_it() {
    let (mut mw, axle, saw, crank) = cranked_blade();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    c.saw_drag.push(drag(saw, 500.0));
    for _ in 0..240 {
        let out = mw.step(&c, |_, _| None);
        assert!(out.saw_hits.iter().all(|h| h.power_w < 1e-6));
    }
    let speed = mw.part(axle).unwrap().speed;
    assert!(speed.abs() < 1e-6, "held still, not at {speed} rad/s");
}
