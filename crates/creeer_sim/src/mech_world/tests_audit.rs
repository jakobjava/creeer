//! Audit-mech findings (docs/audits/audit-mech.md): M1 cam energy, M2 mixed-island
//! parking, m1 rigid-rotation rebuilds, m3 duplicate gear mesh.
use super::tests::ctx;
use super::work_cam::cam_step;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use std::cell::Cell;
use std::f64::consts::TAU;

fn pose_at(origin: DVec3) -> HostPose {
    HostPose {
        position: origin,
        orientation: DQuat::IDENTITY,
        velocity: DVec3::ZERO,
        angular_velocity: DVec3::ZERO,
    }
}

/// One cam axle with a hand crank (lift 0.35 m, hammer 12 kg, arm 0.7 m: the
/// audit's M1 numbers, `m·g·h` ≈ 41.2 J).
fn cam_rig(mw: &mut MechWorld) -> (MechId, MechId, MechId) {
    let axle = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.0, 1.0, 0.0),
        DVec3::Z,
        0.05,
        0.6,
    );
    let cam = mw
        .attach_to_axle(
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
        .attach_to_axle(axle, MechKind::Crank { arm_radius: 0.30 }, 0.25)
        .unwrap();
    (axle, cam, crank)
}

/// M1: rocking the crank across the cam drop must not mint hammer energy. The
/// shaft work in is the crank's, booked at the midpoint velocity exactly as
/// the drivetrain books applied-torque work (`book.rs` backward-Euler
/// midpoint; start-of-tick sampling misbooks the braking ticks at each
/// direction flip by the speed change across the tick), less the shaft's
/// final kinetic energy. Strike energy out may not exceed it.
#[test]
fn crank_rocking_across_cam_drop_creates_no_energy() {
    let mut mw = MechWorld::new();
    let (axle, cam, crank) = cam_rig(&mut mw);
    let dt = 1.0 / 60.0;
    let inertia: f64 = mw
        .parts()
        .filter(|p| p.id == axle || p.axle == Some(axle))
        .map(|p| p.kind.inertia())
        .sum();
    let (mut dir, mut work_in, mut strike_total) = (1.0f64, 0.0f64, 0.0f64);
    let (mut crossings, mut prev_phase) = (0usize, 0.0f64);
    for _ in 0..20_000 {
        let (phase, speed) = {
            let p = mw.part(axle).unwrap();
            (p.angle.rem_euclid(TAU) / TAU, p.speed)
        };
        if phase > 0.85 {
            dir = -1.0;
        } else if phase < 0.80 {
            dir = 1.0;
        }
        let tau_crank = crank_torque(0.30, speed, dir);
        let mut c = ctx(dt);
        c.cranks.push((crank, dir));
        let out = mw.step(&c, |_, _| None);
        work_in += tau_crank * (speed + mw.part(axle).unwrap().speed) * 0.5 * dt;
        for s in &out.strikes {
            if s.cam_id == cam {
                strike_total += s.energy;
            }
        }
        let new_phase = mw.part(axle).unwrap().angle.rem_euclid(TAU) / TAU;
        if prev_phase < 0.82 && new_phase >= 0.82 {
            crossings += 1;
        }
        prev_phase = new_phase;
        if crossings >= 20 {
            break;
        }
    }
    assert!(crossings >= 20, "rocking completed {crossings} crossings");
    let omega = mw.part(axle).unwrap().speed;
    let ke_final = 0.5 * inertia * omega * omega;
    assert!(
        strike_total <= work_in - ke_final + 1e-6 * strike_total,
        "M1: rocking minted energy: strikes {strike_total:.2} J > shaft work in {:.2} J \
         (final KE {ke_final:.2} J)",
        work_in - ke_final
    );
}

/// M1 companion: an honest forward drop still pays the full `m·g·h` strike, and
/// the shaft work in covers it (bearing losses and the shaft's final kinetic
/// energy only add to the in side; 2% covers 60 Hz start-of-tick sampling).
#[test]
fn honest_forward_cam_drop_pays_full_strike_energy() {
    let mut mw = MechWorld::new();
    let (axle, cam, crank) = cam_rig(&mut mw);
    let dt = 1.0 / 60.0;
    let mgh = 12.0 * 9.806_65 * 0.35;
    let (mut work_in, mut strike_total, mut strikes) = (0.0f64, 0.0f64, 0usize);
    let mut c = ctx(dt);
    c.cranks.push((crank, 1.0));
    for _ in 0..900 {
        let speed = mw.part(axle).unwrap().speed;
        work_in += crank_torque(0.30, speed, 1.0) * speed * dt;
        let out = mw.step(&c, |_, _| None);
        for s in &out.strikes {
            if s.cam_id == cam {
                assert!(
                    (s.energy - mgh).abs() < 0.02 * mgh,
                    "honest strike should be m·g·h={mgh:.2} J, got {:.2}",
                    s.energy
                );
                strike_total += s.energy;
                strikes += 1;
            }
        }
    }
    assert!(strikes >= 3, "forward cam struck {strikes} times in 15 s");
    assert!(
        strike_total <= work_in + 0.02 * strike_total,
        "honest strikes {strike_total:.1} J exceed shaft work in {work_in:.1} J"
    );
}

/// M1 companion (synthetic): integrate the cam load torque around a closed
/// forward-then-backward revolution. The load work plus every strike emitted
/// along the way may not be positive (a conservative load returns its energy;
/// a strike must be paid for by the lift).
#[test]
fn cam_closed_loop_load_work_plus_strikes_never_positive() {
    let (lift_m, mass, g) = (0.35, 12.0, 9.806_65);
    let mgh = mass * g * lift_m;
    let steps = 720usize;
    let d = TAU / steps as f64;
    let dt = 1.0 / 60.0;
    let speed = d / dt;
    let (mut peak, mut load_work, mut strike_e) = (0.0f64, 0.0f64, 0.0f64);
    // One full forward revolution plus the tick past the wrap (the strike).
    for i in 0..=steps {
        let theta = (i as f64 * d).rem_euclid(TAU);
        let (_lift, p, tau, strike) = cam_step(peak, theta, speed, dt, lift_m, mass, g);
        peak = p;
        load_work += tau * d;
        if let Some((energy, _)) = strike {
            strike_e += energy;
        }
    }
    // And back the same way, closed.
    for i in (0..steps).rev() {
        let theta = i as f64 * d;
        let (_lift, p, tau, strike) = cam_step(peak, theta, -speed, dt, lift_m, mass, g);
        peak = p;
        load_work += tau * (-d);
        if let Some((energy, _)) = strike {
            strike_e += energy;
        }
    }
    assert!(
        load_work <= 0.01 * mgh,
        "closed loop load work {load_work:.3} J must not be positive"
    );
    assert!(
        load_work + strike_e <= 0.01 * mgh,
        "M1: closed loop load work {load_work:.2} J + strikes {strike_e:.2} J creates energy"
    );
}

/// M2: an island with one present host and one parked host is frozen whole
/// (time does not pass at an absent frame): neither axle advances, and no
/// housing reaction is emitted for the parked entity.
#[test]
fn belt_does_not_drive_parked_axle_in_mixed_island() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.6);
    let a2 = mw.mount_axle(
        MountHost::Entity(77, 0),
        DVec3::new(1.5, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    let p1 = mw
        .attach_to_axle(a1, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    let p2 = mw
        .attach_to_axle(a2, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.30 }, 0.25)
        .unwrap();
    mw.link_belt(p1, p2, 300.0, 0.45).unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    let poses_up = |e: u32, _n: u32| (e == 77).then(|| pose_at(DVec3::ZERO));
    for _ in 0..120 {
        mw.step(&c, poses_up);
    }
    assert!(
        mw.part(a2).unwrap().speed.abs() > 1.0,
        "belted entity axle spins while present: {}",
        mw.part(a2).unwrap().speed
    );
    let (s1, ang1) = (
        mw.part(a1).unwrap().speed.to_bits(),
        mw.part(a1).unwrap().angle.to_bits(),
    );
    let (s2, ang2) = (
        mw.part(a2).unwrap().speed.to_bits(),
        mw.part(a2).unwrap().angle.to_bits(),
    );
    // Park entity 77 only; the world axle keeps being cranked.
    let poses_parked = |_: u32, _: u32| None::<HostPose>;
    let mut reactions77 = 0usize;
    for _ in 0..600 {
        let out = mw.step(&c, poses_parked);
        reactions77 += out.reactions.iter().filter(|r| r.entity == 77).count();
    }
    assert_eq!(
        mw.part(a1).unwrap().speed.to_bits(),
        s1,
        "world axle frozen too"
    );
    assert_eq!(mw.part(a1).unwrap().angle.to_bits(), ang1);
    assert_eq!(
        mw.part(a2).unwrap().speed.to_bits(),
        s2,
        "parked axle speed bit-unchanged"
    );
    assert_eq!(mw.part(a2).unwrap().angle.to_bits(), ang2);
    assert_eq!(reactions77, 0, "no reaction emitted for parked entity 77");
}

/// m1: a belted pair on one frame yawed rigidly (0.2°/tick) has constant
/// relative geometry, so its island must not rebuild (and refactor) each tick.
#[test]
fn rigidly_rotating_island_is_not_stale() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::Entity(77, 0), DVec3::ZERO, DVec3::Z, 0.04, 0.6);
    let a2 = mw.mount_axle(
        MountHost::Entity(77, 0),
        DVec3::new(1.5, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    let p1 = mw
        .attach_to_axle(a1, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    let p2 = mw
        .attach_to_axle(a2, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    mw.link_belt(p1, p2, 300.0, 0.45).unwrap();
    let tick = Cell::new(0usize);
    let poses = |e: u32, _n: u32| {
        (e == 77).then(|| HostPose {
            position: DVec3::ZERO,
            orientation: DQuat::from_axis_angle(DVec3::Y, (0.2 * tick.get() as f64).to_radians()),
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
        })
    };
    let c = ctx(1.0 / 60.0);
    mw.step(&c, poses);
    mw.island_builds = 0;
    for _ in 0..119 {
        tick.set(tick.get() + 1);
        mw.step(&c, poses);
    }
    assert_eq!(
        mw.island_builds, 0,
        "rigidly rotating island rebuilt {} times in 119 ticks",
        mw.island_builds
    );
}

/// m3: a second gear mesh between the same axle pair (different teeth, same
/// centres, different axial offset) is refused at attach, never silently
/// dropped; the first pair keeps constraining at ratio −1.
#[test]
fn second_gear_mesh_on_same_axle_pair_is_not_silently_dropped() {
    let mut mw = MechWorld::new();
    let a = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let b = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.24, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    // First pair: 12T/12T (r 0.12 + 0.12) at axial offset −0.20 m.
    mw.attach_to_axle(
        a,
        MechKind::Gear {
            radius: 0.12,
            teeth: 12,
        },
        -0.20,
    )
    .unwrap();
    mw.attach_to_axle(
        b,
        MechKind::Gear {
            radius: 0.12,
            teeth: 12,
        },
        -0.20,
    )
    .unwrap();
    // Second pair on the same shafts: 12T (r 0.08) / 24T (r 0.16), same 0.24 m
    // centres at axial offset +0.25 m. Ratio −2 contradicts ratio −1. The
    // first gear of the pair still meshes nothing (a plain gear on its
    // shaft); completing the second mesh is refused.
    mw.attach_to_axle(
        a,
        MechKind::Gear {
            radius: 0.08,
            teeth: 12,
        },
        0.25,
    )
    .expect("a lone gear meshes nothing yet");
    let completing = mw.attach_to_axle(
        b,
        MechKind::Gear {
            radius: 0.16,
            teeth: 24,
        },
        0.25,
    );
    assert_eq!(
        completing, None,
        "second gear mesh on the same axle pair refused at attach"
    );
    let crank = mw
        .attach_to_axle(a, MechKind::Crank { arm_radius: 0.30 }, 0.35)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    for _ in 0..120 {
        mw.step(&c, |_, _| None);
    }
    let w1 = mw.part(a).unwrap().speed;
    let w2 = mw.part(b).unwrap().speed;
    assert!(w1 > 1.0, "cranked shaft turns: {w1}");
    assert!(
        (w2 + w1).abs() < 0.2,
        "first pair intact at ratio −1: w1={w1}, w2={w2}"
    );
}
