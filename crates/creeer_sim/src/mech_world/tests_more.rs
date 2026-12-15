use super::tests::ctx;
use super::*;
use creeer_math::glam::DVec3;

#[test]
fn wind_blades_spin_up_self_limit_and_push_host_structure() {
    let mut mw = MechWorld::new();
    let host = MountHost::Entity(42, 0);
    let axle = mw.mount_axle(host, DVec3::new(0.0, 3.0, 0.0), DVec3::X, 0.06, 0.8);
    let rotor = mw
        .attach_to_axle(
            axle,
            MechKind::Blades {
                count: 4,
                length: 1.6,
                chord: 0.32,
                pitch: 0.35,
                rotor: RotorGeom::Sail,
            },
            0.3,
        )
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.rotor_flow.push(RotorFlow {
        part: rotor,
        velocity: DVec3::new(8.0, 0.0, 0.0),
        density: 1.225,
        discharge: 0.0,
        head: 0.0,
        immersion: 0.0,
    });
    let mut saw_thrust = false;
    for _ in 0..300 {
        let out = mw.step(&c, |_, _| Some(HostPose::default()));
        if out
            .reactions
            .iter()
            .any(|r| r.entity == 42 && r.force.x > 1.0)
        {
            saw_thrust = true;
        }
    }
    let w = mw.part(axle).unwrap().speed;
    assert!(
        w > 1.5 && w < 40.0,
        "wind rotor should spin and self-limit: {w}"
    );
    assert!(
        saw_thrust,
        "wind rotor must apply axial thrust to host frame"
    );
}

#[test]
fn winch_hoists_load_applies_reaction_and_brake_holds() {
    let mut mw = MechWorld::new();
    let host = MountHost::Entity(10, 0);
    let axle = mw.mount_axle(host, DVec3::new(0.0, 2.5, 0.0), DVec3::Z, 0.05, 0.8);
    let winch = mw
        .attach_to_axle(
            axle,
            MechKind::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            0.0,
        )
        .unwrap();
    let crank = mw
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.35 }, 0.35)
        .unwrap();
    let mut load_y = 0.5_f64;
    let mut load_vy = 0.0_f64;
    let mass = 25.0;
    assert!(mw.hook_winch(winch, Some((99, 0, DVec3::new(0.0, load_y, 0.0)))));
    let dt = 1.0 / 60.0;
    let mut host_down_force = 0.0_f64;
    for _ in 0..180 {
        let mut c = ctx(dt);
        c.cranks.push((crank, 1.0));
        c.bodies.push(BodyProbe {
            entity: 99,
            node: 0,
            position: DVec3::new(0.0, load_y, 0.0),
            velocity: DVec3::new(0.0, load_vy, 0.0),
            mass,
            radius: 0.2,
            is_timber: false,
        });
        let out = mw.step(&c, |_, _| Some(HostPose::default()));
        let fy: f64 = out
            .reactions
            .iter()
            .filter(|r| r.entity == 99)
            .map(|r| r.force.y)
            .sum();
        let host_fy: f64 = out
            .reactions
            .iter()
            .filter(|r| r.entity == 10)
            .map(|r| r.force.y)
            .sum();
        host_down_force = host_down_force.min(host_fy);
        load_vy += (fy / mass - 9.806_65) * dt;
        load_y = (load_y + load_vy * dt).max(0.0);
    }
    assert!(
        load_y > 1.2,
        "cranked winch should hoist 25 kg block: y={load_y:.2}"
    );
    assert!(
        host_down_force < -200.0,
        "hoisting 25 kg must pull down on host frame: {host_down_force:.1} N"
    );
    // Lock ratchet brake, stop cranking: block must stay suspended.
    let hoisted = load_y;
    mw.toggle_brake(winch);
    for _ in 0..120 {
        let mut c = ctx(dt);
        c.bodies.push(BodyProbe {
            entity: 99,
            node: 0,
            position: DVec3::new(0.0, load_y, 0.0),
            velocity: DVec3::new(0.0, load_vy, 0.0),
            mass,
            radius: 0.2,
            is_timber: false,
        });
        let out = mw.step(&c, |_, _| Some(HostPose::default()));
        let fy: f64 = out
            .reactions
            .iter()
            .filter(|r| r.entity == 99)
            .map(|r| r.force.y)
            .sum();
        load_vy += (fy / mass - 9.806_65) * dt;
        load_y = (load_y + load_vy * dt).max(0.0);
    }
    assert!(
        (load_y - hoisted).abs() < 0.08,
        "ratchet brake must hold load in air: was {hoisted:.2}, now {load_y:.2}"
    );
    // Release brake: block drops to ground, rope goes slack, crank stops quickly instead of free-spinning.
    mw.toggle_brake(winch);
    for _ in 0..150 {
        let mut c = ctx(dt);
        c.bodies.push(BodyProbe {
            entity: 99,
            node: 0,
            position: DVec3::new(0.0, load_y, 0.0),
            velocity: DVec3::new(0.0, load_vy, 0.0),
            mass,
            radius: 0.2,
            is_timber: false,
        });
        let out = mw.step(&c, |_, _| Some(HostPose::default()));
        let fy: f64 = out
            .reactions
            .iter()
            .filter(|r| r.entity == 99)
            .map(|r| r.force.y)
            .sum();
        load_vy += (fy / mass - 9.806_65) * dt;
        load_y += load_vy * dt;
        if load_y <= 0.0 {
            load_y = 0.0;
            load_vy = 0.0;
        }
    }
    let final_omega = mw.part(axle).unwrap().speed.abs();
    assert!(
        final_omega < 0.25,
        "released winch must stop spinning once load hits ground: omega={final_omega:.2}"
    );
}

#[test]
fn trip_hammer_cam_delivers_periodic_drop_impulses() {
    let mut mw = MechWorld::new();
    let axle = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.0, 1.0, 0.0),
        DVec3::Z,
        0.05,
        0.6,
    );
    mw.attach_to_axle(
        axle,
        MechKind::Cam {
            lift: 0.35,
            hammer_mass: 12.0,
            arm_len: 0.7,
            head_material: "steel_hardened".into(),
        },
        0.0,
    )
    .unwrap();
    let crank = mw
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.35 }, 0.25)
        .unwrap();
    let mut strikes = 0usize;
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    c.bodies.push(BodyProbe {
        entity: 77,
        node: 0,
        position: DVec3::new(0.0, 0.3, 0.0),
        velocity: DVec3::ZERO,
        mass: 10.0,
        radius: 0.15,
        is_timber: false,
    });
    for _ in 0..180 {
        let out = mw.step(&c, |_, _| None);
        for s in &out.strikes {
            assert_eq!(s.target, Some(77));
            assert!(s.energy > 20.0 && s.impulse.y < -15.0);
            strikes += 1;
        }
    }
    assert!(strikes >= 2, "cam should strike repeatedly: {strikes}");
}

#[test]
fn topology_edit_preserves_running_shaft_speed() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.05, 0.8);
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    for _ in 0..60 {
        mw.step(&c, |_, _| None);
    }
    let before = mw.part(a1).unwrap().speed;
    assert!(before > 5.0);
    // Add an unrelated axle elsewhere (triggers P4 dirty rebuild) and step with no crank.
    mw.mount_axle(
        MountHost::World,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::Z,
        0.05,
        0.6,
    );
    c.cranks.clear();
    mw.step(&c, |_, _| None);
    let after = mw.part(a1).unwrap().speed;
    assert!(
        (after - before).abs() < 0.5,
        "P4 topology rebuild must preserve speed: before={before}, after={after}"
    );
}

#[test]
fn winch_pauses_when_hooked_load_is_absent() {
    let mut mw = MechWorld::new();
    let host = MountHost::Entity(10, 0);
    let axle = mw.mount_axle(host, DVec3::new(0.0, 2.5, 0.0), DVec3::Z, 0.05, 0.8);
    let winch = mw
        .attach_to_axle(
            axle,
            MechKind::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            0.0,
        )
        .unwrap();
    let crank = mw
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.35 }, 0.35)
        .unwrap();
    let load = DVec3::new(0.0, 0.5, 0.0);
    assert!(mw.hook_winch(winch, Some((99, 0, load))));
    let dt = 1.0 / 60.0;
    // The probe load hangs on the rope: while present it rides at exactly the paid-out
    // length below the drum (a hoisted load following the drum, stretch ~0).
    let probe = |present: bool, rope_out: f64| {
        let mut c = ctx(dt);
        c.cranks.push((crank, 1.0));
        if present {
            c.bodies.push(BodyProbe {
                entity: 99,
                node: 0,
                position: DVec3::new(0.0, 2.5 - rope_out, 0.0),
                velocity: DVec3::ZERO,
                mass: 25.0,
                radius: 0.2,
                is_timber: false,
            });
        }
        c
    };
    // Crank with the load present until the drum has clearly wound rope in (the wound
    // amount is set by spin-up, so wind by outcome, not by a tick count).
    let mut wound = mw.part(winch).unwrap().rope_out;
    for _ in 0..600 {
        if wound < 1.9 {
            break;
        }
        mw.step(&probe(true, wound), |_, _| Some(HostPose::default()));
        wound = mw.part(winch).unwrap().rope_out;
    }
    assert!(wound < 1.95, "present load: drum winds rope in ({wound})");
    for _ in 0..60 {
        mw.step(&probe(false, wound), |_, _| Some(HostPose::default()));
    }
    let p = mw.part(winch).unwrap();
    assert_eq!(
        p.rope_out, wound,
        "absent load: rope out must not advance blind"
    );
    assert!(
        p.speed.abs() < 0.05,
        "absent load: drum stalls against the held rope, speed {}",
        p.speed
    );
    mw.step(&probe(true, wound), |_, _| Some(HostPose::default()));
    let p = mw.part(winch).unwrap();
    let stretch = ((DVec3::new(0.0, 2.5 - wound, 0.0) - DVec3::new(0.0, 2.5, 0.0)).length()
        - p.rope_out)
        .max(0.0);
    assert!(
        p.tension.is_finite() && p.tension <= 40_000.0 * stretch + 1_000.0,
        "no tension spike on return: {} N at stretch {stretch} m",
        p.tension
    );
}

/// A friction belt can only run between parallel pulleys (within ~10°, as for gears and
/// coaxial shafts): perpendicular shafts have no belt that ties their speeds (mech #9).
#[test]
fn belt_between_perpendicular_pulleys_is_refused() {
    let mut mw = MechWorld::new();
    let east = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::X, 0.04, 0.6);
    let north = mw.mount_axle(
        MountHost::World,
        DVec3::new(1.5, 0.0, 0.0),
        DVec3::Y,
        0.04,
        0.6,
    );
    let pe = mw
        .attach_to_axle(east, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    let pn = mw
        .attach_to_axle(north, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    assert_eq!(
        mw.link_belt(pe, pn, 300.0, 0.45),
        None,
        "perpendicular pulleys cannot be belted"
    );
    // A parallel pair still links.
    let east2 = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.0, 1.5, 0.0),
        DVec3::X,
        0.04,
        0.6,
    );
    let pe2 = mw
        .attach_to_axle(east2, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    assert!(
        mw.link_belt(pe, pe2, 300.0, 0.45).is_some(),
        "parallel pulleys still link"
    );
}
