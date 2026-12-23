use super::*;
use creeer_math::glam::DVec3;

fn ctx(dt: f64) -> StepContext {
    StepContext {
        dt,
        gravity: DVec3::new(0.0, -9.806_65, 0.0),
        part_gravity: Vec::new(),
        rotor_flow: Vec::new(),
        cranks: Vec::new(),
        bodies: Vec::new(),
        saw_drag: Vec::new(),
    }
}

#[test]
fn snapshot_restores_parts_belts_and_fresh_ids() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let p1 = mw
        .attach_to_axle(a1, MechKind::Pulley { radius: 0.2 }, 0.2)
        .unwrap();
    let a2 = mw.mount_axle(
        MountHost::World,
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    let p2 = mw
        .attach_to_axle(a2, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    mw.link_belt(p1, p2, 300.0, 0.45).unwrap();
    let (parts, belts, next_id, next_belt, revision, elem_state) = mw.snapshot();
    assert_eq!(parts.len(), 4);
    assert_eq!(belts.len(), 1);
    let mut restored = MechWorld::new();
    restored.restore(parts, belts, next_id, next_belt, revision, elem_state);
    assert_eq!(restored.parts().count(), 4);
    assert_eq!(restored.belts().count(), 1);
    assert_eq!(restored.revision, revision);
    // The restored world steps (islands rebuild) and never reissues an id.
    let c = ctx(1.0 / 60.0);
    restored.step(&c, |_, _| None);
    let fresh = restored.mount_axle(
        MountHost::World,
        DVec3::new(3.0, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    assert!(
        fresh > 4,
        "fresh id {fresh} continued past the restored parts"
    );
    // A save that under-reports its next id still cannot collide.
    let (parts, belts, _, _, revision, elem_state) = mw.snapshot();
    let mut repaired = MechWorld::new();
    repaired.restore(parts, belts, 1, 1, revision, elem_state);
    let fresh = repaired.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.6);
    assert!(fresh > 4, "id {fresh} was raised past the restored parts");
}

/// A world saved and loaded mid-run steps bit-for-bit like the live one: shaft twists,
/// belt grips and carried torques are state, not detail to reset (mech #5).
#[test]
fn loaded_island_steps_bit_identically() {
    fn build() -> (MechWorld, u32, u32) {
        let mut mw = MechWorld::new();
        // Coaxial shaft pair: cranked axle against a braked one, so the compliant
        // coupling carries the crank torque as a standing twist.
        let a1 = mw.mount_axle(
            MountHost::World,
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::Z,
            0.04,
            0.8,
        );
        let a2 = mw.mount_axle(
            MountHost::World,
            DVec3::new(0.0, 0.0, 0.9),
            DVec3::Z,
            0.04,
            0.8,
        );
        let crank = mw
            .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.35 }, 0.3)
            .unwrap();
        mw.toggle_brake(a2);
        // Belt pair slipping against a braked output at low pretension.
        let a3 = mw.mount_axle(
            MountHost::World,
            DVec3::new(3.0, 0.0, 0.0),
            DVec3::Z,
            0.04,
            0.6,
        );
        let a4 = mw.mount_axle(
            MountHost::World,
            DVec3::new(4.5, 0.0, 0.0),
            DVec3::Z,
            0.04,
            0.6,
        );
        let p3 = mw
            .attach_to_axle(a3, MechKind::Pulley { radius: 0.2 }, 0.0)
            .unwrap();
        let p4 = mw
            .attach_to_axle(a4, MechKind::Pulley { radius: 0.2 }, 0.0)
            .unwrap();
        let crank2 = mw
            .attach_to_axle(a3, MechKind::Crank { arm_radius: 0.35 }, 0.2)
            .unwrap();
        mw.link_belt(p3, p4, 40.0, 0.3).unwrap();
        mw.toggle_brake(a4);
        (mw, crank, crank2)
    }
    let (mut live, crank, crank2) = build();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    c.cranks.push((crank2, 1.0));
    for _ in 0..120 {
        live.step(&c, |_, _| None);
    }
    let (parts, belts, next_id, next_belt, revision, elem_state) = live.snapshot();
    let mut restored = MechWorld::new();
    restored.restore(parts, belts, next_id, next_belt, revision, elem_state);
    for _ in 0..120 {
        live.step(&c, |_, _| None);
        restored.step(&c, |_, _| None);
    }
    let bits = |w: &MechWorld| -> Vec<(u32, u64, u64, u64)> {
        w.parts()
            .map(|p| {
                (
                    p.id,
                    p.speed.to_bits(),
                    p.angle.to_bits(),
                    p.torque.to_bits(),
                )
            })
            .collect()
    };
    assert_eq!(
        bits(&live),
        bits(&restored),
        "restored world must step bit-identically (twist/grip state kept)"
    );
    let slipping = |w: &MechWorld| -> Vec<bool> { w.belts().map(|b| b.slipping).collect() };
    assert_eq!(slipping(&live), slipping(&restored));
}

/// REVIEW-2 #3: a crafted save's element state is clamped to physical
/// ranges at restore, so a twist of ~1e300 cannot overflow the shaft's
/// strain energy (`½kφ²`) into inf/NaN on the next step. Bounds come from
/// the mech data itself: a shaft's twist at the strongest holding torque
/// (the brake capacity) over its stiffness, a gear's twist within its
/// backlash play, a belt's carried torque within its capstan capacity,
/// and zero twist for elements whose twist has no meaning (belt, bearing,
/// brake twists are never integrated — a running machine saves 0 there).
#[test]
fn crafted_save_element_state_is_clamped_to_physical_ranges() {
    use creeer_mech::{Flow, Grip};
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let a2 = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.0, 0.0, 0.9),
        DVec3::Z,
        0.04,
        0.8,
    );
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.35 }, 0.3)
        .unwrap();
    mw.toggle_brake(a2);
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    for _ in 0..60 {
        mw.step(&c, |_, _| None);
    }
    let (parts, belts, next_id, next_belt, revision, mut elem_state) = mw.snapshot();
    // Tamper: absurd twists/carried on every element kind a save can name.
    for s in &mut elem_state {
        s.twist = 1e300;
        s.carried = -1e300;
    }
    elem_state.push(ElemState {
        key: ElemKey::Gear(a1, a2),
        twist: 1e300,
        carried: 1e300,
        grip: Grip::Meshed(1),
        flow: Flow::Forward,
    });
    elem_state.push(ElemState {
        key: ElemKey::Belt(999),
        twist: 1e300,
        carried: 1e300,
        grip: Grip::Stuck,
        flow: Flow::Forward,
    });
    let mut restored = MechWorld::new();
    restored.restore(parts, belts, next_id, next_belt, revision, elem_state);
    // Before any step, the pending state already reads clamped.
    let pending = restored.snapshot().5;
    for s in &pending {
        assert!(
            s.twist.is_finite() && s.carried.is_finite(),
            "restored state finite: {s:?}"
        );
        match s.key {
            ElemKey::Shaft(..) => {
                assert!(
                    s.twist.abs() <= 4_000.0 / 6_000.0,
                    "shaft twist within brake-capacity/stiffness: {s:?}"
                );
                assert!(s.carried.abs() <= 4_000.0, "shaft carried: {s:?}");
            }
            ElemKey::Gear(..) => assert!(
                s.twist.abs() <= 0.01,
                "gear twist within its backlash play: {s:?}"
            ),
            ElemKey::Belt(_)
            | ElemKey::Bearing(_)
            | ElemKey::Brake(_)
            | ElemKey::CrankSlider(..) => {
                assert_eq!(s.twist, 0.0, "twist has no meaning for this element: {s:?}")
            }
        }
    }
    // And it steps clean: no inf/NaN speeds, twists or carried torques.
    for _ in 0..120 {
        restored.step(&c, |_, _| None);
    }
    for p in restored.parts() {
        assert!(
            p.speed.is_finite() && p.angle.is_finite() && p.torque.is_finite(),
            "part {} stays finite: speed {} torque {}",
            p.id,
            p.speed,
            p.torque
        );
    }
    for s in restored.snapshot().5 {
        assert!(
            s.twist.is_finite() && s.carried.is_finite() && s.twist.abs() < 1e6,
            "stepped state finite and bounded: {s:?}"
        );
    }
}

#[test]
fn saw_kerf_is_kept_in_the_physical_range_for_steel_blades() {
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let thin = mw
        .attach_to_axle(
            axle,
            MechKind::Saw {
                radius: 0.28,
                kerf: 0.0001,
                pitch: 0.008,
                head_material: "steel_hardened".into(),
            },
            0.0,
        )
        .unwrap();
    let wide = mw
        .attach_to_axle(
            axle,
            MechKind::Saw {
                radius: 0.28,
                kerf: 0.05,
                pitch: 0.008,
                head_material: "steel_hardened".into(),
            },
            0.1,
        )
        .unwrap();
    let kerf_of = |id| match &mw.part(id).unwrap().kind {
        MechKind::Saw { kerf, .. } => *kerf,
        other => panic!("expected a saw, got {other:?}"),
    };
    assert_eq!(kerf_of(thin), 0.0015);
    assert_eq!(kerf_of(wide), 0.008);
}
