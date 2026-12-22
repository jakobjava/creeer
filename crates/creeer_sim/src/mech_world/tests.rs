use super::*;
use creeer_math::glam::DVec3;

pub(super) fn ctx(dt: f64) -> StepContext {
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
fn auto_meshing_spur_gears_multiply_speed_and_reverse_direction() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let a2 = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.36, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    // 12T (r = 0.12) meshes with 24T (r = 0.24) at centre distance 0.36 m => ratio = -0.5.
    mw.attach_to_axle(
        a1,
        MechKind::Gear {
            radius: 0.12,
            teeth: 12,
        },
        0.0,
    )
    .expect("gear 1");
    mw.attach_to_axle(
        a2,
        MechKind::Gear {
            radius: 0.24,
            teeth: 24,
        },
        0.0,
    )
    .expect("gear 2");
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .expect("crank");
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    for _ in 0..90 {
        mw.step(&c, |_, _| None);
    }
    let w1 = mw.part(a1).unwrap().speed;
    let w2 = mw.part(a2).unwrap().speed;
    assert!(w1 > 5.0, "input shaft should spin up under crank: {w1}");
    assert!(
        (w2 + 0.5 * w1).abs() < 0.15,
        "24T output should turn at -0.5 × 12T input: w1={w1}, w2={w2}"
    );
}

#[test]
fn belt_transmits_torque_and_slips_under_overload() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.6);
    let a2 = mw.mount_axle(
        MountHost::World,
        DVec3::new(1.5, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    let p1 = mw
        .attach_to_axle(a1, MechKind::Pulley { radius: 0.20 }, 0.0)
        .unwrap();
    let p2 = mw
        .attach_to_axle(a2, MechKind::Pulley { radius: 0.20 }, 0.0)
        .unwrap();
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.30 }, 0.25)
        .unwrap();
    // Low pretension so a locked output brake forces belt slip.
    let belt = mw.link_belt(p1, p2, 50.0, 0.3).unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    // Free output: belt grips and drives a2 at matching speed.
    for _ in 0..60 {
        mw.step(&c, |_, _| None);
    }
    let w1 = mw.part(a1).unwrap().speed;
    let w2 = mw.part(a2).unwrap().speed;
    assert!(w1 > 4.0 && (w1 - w2).abs() < 0.2, "w1={w1}, w2={w2}");
    // Engage brake on a2: belt must slip while crank keeps turning a1.
    mw.toggle_brake(a2);
    for _ in 0..30 {
        mw.step(&c, |_, _| None);
    }
    let b = mw.belts().find(|x| x.id == belt).unwrap();
    assert!(b.slipping, "overloaded belt should slip");
    assert!(mw.part(a2).unwrap().speed.abs() < 0.05);
    assert!(mw.part(a1).unwrap().speed > 1.0);
}

/// Capstan capacity ΔT·r acts on the pulley the element calls `a`; the same physical belt
/// must slip at the same driver torque whichever pulley was clicked first (mech #6).
/// Pretension 102.7 N at μ=0.45 gives ΔT = 2·102.7·(e^μ π−1)/(e^μ π+1) ≈ 125 N, so the slip
/// limit on the 0.24 m driver is ≈30 N·m: a 40 N·m-stall crank then settles where its
/// Hill falloff meets 30 N·m, ω ≈ 11·(1−30/40) ≈ 2.8 rad/s, against a braked output.
#[test]
fn belt_slip_threshold_does_not_depend_on_click_order() {
    fn settled_driver_speed(driver_first: bool) -> f64 {
        let mut mw = MechWorld::new();
        let driver = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.6);
        let driven = mw.mount_axle(
            MountHost::World,
            DVec3::new(1.5, 0.0, 0.0),
            DVec3::Z,
            0.04,
            0.6,
        );
        let p_driver = mw
            .attach_to_axle(driver, MechKind::Pulley { radius: 0.24 }, 0.0)
            .unwrap();
        let p_driven = mw
            .attach_to_axle(driven, MechKind::Pulley { radius: 0.16 }, 0.0)
            .unwrap();
        let crank = mw
            .attach_to_axle(driver, MechKind::Crank { arm_radius: 0.30 }, 0.25)
            .unwrap();
        if driver_first {
            mw.link_belt(p_driver, p_driven, 102.7, 0.45).unwrap();
        } else {
            mw.link_belt(p_driven, p_driver, 102.7, 0.45).unwrap();
        }
        mw.toggle_brake(driven);
        let mut c = ctx(1.0 / 60.0);
        c.cranks.push((crank, 1.0));
        for _ in 0..180 {
            mw.step(&c, |_, _| None);
        }
        assert!(
            mw.belts().next().unwrap().slipping,
            "braked output must force the belt to slip"
        );
        assert!(mw.part(driven).unwrap().speed.abs() < 0.05);
        mw.part(driver).unwrap().speed
    }
    for driver_first in [true, false] {
        let w = settled_driver_speed(driver_first);
        assert!(
            (2.0..4.0).contains(&w),
            "driver-first={driver_first}: slipping crank should settle near 2.8 rad/s \
             (30 N·m cap), got {w:.2}"
        );
    }
}

#[test]
fn four_gear_loop_rotates() {
    let mut mw = MechWorld::new();
    let corners = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(0.24, 0.0, 0.0),
        DVec3::new(0.24, 0.24, 0.0),
        DVec3::new(0.0, 0.24, 0.0),
    ];
    let mut axles = Vec::new();
    for at in corners {
        let axle = mw.mount_axle(MountHost::World, at, DVec3::Z, 0.04, 0.8);
        mw.attach_to_axle(
            axle,
            MechKind::Gear {
                radius: 0.12,
                teeth: 12,
            },
            0.0,
        )
        .unwrap();
        axles.push(axle);
    }
    let crank = mw
        .attach_to_axle(axles[0], MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    // ≫4000 N·m of input (300 crank entries): a fake cycle brake would lock this
    // consistent loop solid at any torque, so rotating here is what proves the
    // closing mesh is a gear (mech #8; the triangle test below cannot prove it —
    // a stuck fake brake also reads as jammed there).
    for _ in 0..300 {
        c.cranks.push((crank, 1.0));
    }
    for _ in 0..360 {
        mw.step(&c, |_, _| None);
    }
    let w: Vec<f64> = axles.iter().map(|a| mw.part(*a).unwrap().speed).collect();
    for (i, &wi) in w.iter().enumerate() {
        assert!(wi.abs() > 1.0, "loop gear {i} should turn: speeds {w:?}");
        let next = w[(i + 1) % 4];
        assert!(
            (wi + next).abs() < 1e-6,
            "neighbours counter-rotate at equal teeth: {w:?}"
        );
    }
}

/// Three equal gears in a triangle: every pair meshes, but the ratio product around the
/// loop is (−1)³ ≠ 1, so the loop genuinely jams at ω=0 (mech #8). The repeated crank
/// entries stand in for a prime mover delivering ≫4000 N·m; the jam must still hold.
/// (This test alone cannot tell a gear jam from the old fake brake — a stuck brake
/// reads the same here; `four_gear_loop_rotates` above is the discriminator.)
#[test]
fn three_gear_loop_jams() {
    let mut mw = MechWorld::new();
    let centres = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(0.24, 0.0, 0.0),
        DVec3::new(0.12, 0.207_846, 0.0),
    ];
    let mut axles = Vec::new();
    for at in centres {
        let axle = mw.mount_axle(MountHost::World, at, DVec3::Z, 0.04, 0.8);
        mw.attach_to_axle(
            axle,
            MechKind::Gear {
                radius: 0.12,
                teeth: 12,
            },
            0.0,
        )
        .unwrap();
        axles.push(axle);
    }
    let crank = mw
        .attach_to_axle(axles[0], MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    for _ in 0..300 {
        c.cranks.push((crank, 1.0));
    }
    for _ in 0..180 {
        mw.step(&c, |_, _| None);
    }
    for a in &axles {
        let w = mw.part(*a).unwrap().speed;
        assert!(w.abs() < 1e-9, "jammed triangle must not turn: w={w}");
    }
}

/// Degenerate specs must be refused at every boundary (command, attach, restore), never
/// reaching the solver as a zero gear ratio, a negative capstan capacity, or a negative
/// axle length for `clamp` to panic on (mech #2).
#[test]
fn degenerate_mech_specs_are_refused() {
    let mut mw = MechWorld::new();
    let a = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    for kind in [
        MechKind::Gear {
            radius: 0.12,
            teeth: 0,
        },
        MechKind::Gear {
            radius: f64::NAN,
            teeth: 12,
        },
        MechKind::Gear {
            radius: f64::INFINITY,
            teeth: 12,
        },
        MechKind::Gear {
            radius: -0.12,
            teeth: 12,
        },
        MechKind::Pulley { radius: -0.2 },
        MechKind::Pulley { radius: 0.0 },
        MechKind::Crank {
            arm_radius: f64::INFINITY,
        },
        MechKind::Blades {
            count: 0,
            length: 1.0,
            chord: 0.3,
            pitch: 0.3,
            rotor: RotorGeom::Sail,
        },
        MechKind::Blades {
            count: 4,
            length: -1.0,
            chord: 0.3,
            pitch: 0.3,
            rotor: RotorGeom::Sail,
        },
        MechKind::Winch {
            radius: 0.1,
            max_rope: -1.0,
        },
        MechKind::Cam {
            lift: 0.3,
            hammer_mass: -12.0,
            arm_len: 0.7,
            head_material: "steel_hardened".into(),
        },
        MechKind::Saw {
            radius: 0.2,
            kerf: f64::NAN,
            pitch: 0.008,
            head_material: "steel_hardened".into(),
        },
        MechKind::Saw {
            radius: -0.2,
            kerf: 0.004,
            pitch: 0.008,
            head_material: "steel_hardened".into(),
        },
    ] {
        assert_eq!(
            mw.attach_to_axle(a, kind.clone(), 0.0),
            None,
            "degenerate {kind:?} refused"
        );
    }
    assert_eq!(
        mw.attach_to_axle(a, MechKind::Pulley { radius: 0.2 }, f64::NAN),
        None,
        "non-finite axial offset refused"
    );
    // mount_axle cannot refuse (it returns an id), so it sanitises instead.
    let c = mw.mount_axle(
        MountHost::World,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::Z,
        f64::NAN,
        -3.0,
    );
    let MechKind::Axle { radius, length } = mw.part(c).unwrap().kind else {
        panic!("expected an axle");
    };
    assert!(radius.is_finite() && radius > 0.0 && length.is_finite() && length > 0.0);
    assert!(
        mw.attach_to_axle(c, MechKind::Pulley { radius: 0.2 }, 0.0)
            .is_some()
    );
    // Negative belt capacity is nonsense at the core too: no tension, no radius, no cap.
    assert_eq!(
        creeer_mech::belt_capacity(-100.0, 0.2, std::f64::consts::PI, 0.45),
        0.0
    );
    assert_eq!(
        creeer_mech::belt_capacity(100.0, -0.2, std::f64::consts::PI, 0.45),
        0.0
    );
    assert_eq!(
        creeer_mech::belt_capacity(f64::NAN, 0.2, std::f64::consts::PI, 0.45),
        0.0
    );
    // A restored negative-length axle is dropped, so attaching to it cannot panic in clamp.
    let mut bad = mw.part(a).unwrap().clone();
    bad.kind = MechKind::Axle {
        radius: 0.04,
        length: -1.0,
    };
    let mut restored = MechWorld::new();
    restored.restore(vec![bad], Vec::new(), 10, 10, 7, Vec::new());
    assert!(
        restored.part(a).is_none(),
        "degenerate restored axle dropped"
    );
    assert_eq!(
        restored.attach_to_axle(a, MechKind::Pulley { radius: 0.2 }, 0.0),
        None
    );
    restored.step(&ctx(1.0 / 60.0), |_, _| None);
}

/// Topology rediscovery compares neighbours, not every pair (mech #14): 2000 axles
/// spread 20 m apart rediscover with a handful of candidate comparisons, where the
/// old all-pairs scan compared ~2M. One more mount must not cost O(n²) per tick.
#[test]
fn rebuild_scales_with_neighbours_not_parts() {
    let mut mw = MechWorld::new();
    let mut axles = Vec::new();
    for i in 0..2000 {
        let x = (i % 50) as f64 * 20.0;
        let y = (i / 50) as f64 * 20.0;
        axles.push(mw.mount_axle(MountHost::World, DVec3::new(x, y, 0.0), DVec3::Z, 0.04, 0.8));
    }
    mw.step(&ctx(1.0 / 60.0), |_, _| None);
    let (_, compared) =
        super::topology_edges::collect_edges(&mw.parts, &mw.belts, &mw.measured, &axles);
    assert!(
        compared < 50,
        "2000 far-apart axles: {compared} candidate pairs compared (want < 50)"
    );
}
