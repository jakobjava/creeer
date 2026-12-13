//! Round-1 review fixes (2026-12-13): item 1 mixed-island gather gate,
//! item 3 orbit-around-anchor stamps, item 5 cam interval sampling,
//! item 6 gear-ratio reuse stamp, item 2 worst-tick evidence.
use super::tests::ctx;
use super::tests_audit2::gear_chain;
use super::work_cam::cam_step;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use std::time::Instant;

fn pose_at(origin: DVec3) -> HostPose {
    HostPose {
        position: origin,
        orientation: DQuat::IDENTITY,
        velocity: DVec3::ZERO,
        angular_velocity: DVec3::ZERO,
    }
}

/// Item 1: `gather_work` must not run for a frozen (mixed, partly parked)
/// island. A world-host winch/saw/cam belted through a parked entity axle
/// winds rope, cuts and reacts every tick at frozen speed/angle today —
/// free hoisting/cutting while bit-frozen. Extends the round-0 M2 test
/// (belt+crank only) to winch + saw + cam through the same gather path.
#[test]
fn mixed_island_gathers_no_work_when_a_host_is_parked() {
    let mut mw = MechWorld::new();
    let a = mw.mount_axle(MountHost::World, DVec3::new(0.0, 2.0, 0.0), DVec3::Z, 0.04, 0.6);
    let b = mw.mount_axle(
        MountHost::Entity(77, 0),
        DVec3::new(1.5, 2.0, 0.0),
        DVec3::Z,
        0.04,
        0.6,
    );
    let c_axle = mw.mount_axle(MountHost::World, DVec3::new(3.0, 2.0, 0.0), DVec3::Z, 0.04, 0.6);
    let pa = mw
        .attach_to_axle(a, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    let winch = mw
        .attach_to_axle(
            a,
            MechKind::Winch {
                radius: 0.12,
                max_rope: 8.0,
            },
            0.15,
        )
        .unwrap();
    let cam = mw
        .attach_to_axle(
            a,
            MechKind::Cam {
                lift: 0.35,
                hammer_mass: 12.0,
                arm_len: 0.7,
            },
            -0.25,
        )
        .unwrap();
    let crank = mw
        .attach_to_axle(a, MechKind::Crank { arm_radius: 0.30 }, 0.25)
        .unwrap();
    let pb1 = mw
        .attach_to_axle(b, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    let pb2 = mw
        .attach_to_axle(b, MechKind::Pulley { radius: 0.2 }, 0.2)
        .unwrap();
    let pc = mw
        .attach_to_axle(c_axle, MechKind::Pulley { radius: 0.2 }, 0.0)
        .unwrap();
    let saw = mw
        .attach_to_axle(
            c_axle,
            MechKind::Saw {
                radius: 0.28,
                kerf: 0.004,
            },
            0.2,
        )
        .unwrap();
    mw.link_belt(pa, pb1, 2000.0, 1.2).unwrap();
    mw.link_belt(pb2, pc, 2000.0, 1.2).unwrap();
    mw.refresh_poses(&|_, _| None::<HostPose>);
    let drum0 = mw.part(winch).unwrap().world_pos;
    let load0 = drum0 + DVec3::new(0.0, -3.0, 0.0);
    assert!(mw.hook_winch(winch, Some((99, 0, load0))), "winch hooked");
    let mut c = ctx(1.0 / 60.0);
    for _ in 0..60 {
        c.cranks.push((crank, 1.0));
    }
    let poses_up = |e: u32, _n: u32| (e == 77).then(|| pose_at(DVec3::ZERO));
    // Bodies are re-placed each tick from the parts' current poses: the
    // hooked load hangs taut (0.05 m stretch) below the drum, the timber
    // sits in the saw's reach. Run until every effect is witnessed live.
    let (mut n_react, mut n_saw, mut n_strike) = (0usize, 0usize, 0usize);
    for _ in 0..600 {
        let drum = mw.part(winch).unwrap().world_pos;
        let rope = mw.part(winch).unwrap().rope_out;
        let saw_pos = mw.part(saw).unwrap().world_pos;
        c.bodies = vec![
            BodyProbe {
                entity: 99,
                node: 0,
                position: drum + DVec3::new(0.0, -(rope + 0.05), 0.0),
                velocity: DVec3::ZERO,
                mass: 50.0,
                radius: 0.2,
                is_timber: false,
            },
            BodyProbe {
                entity: 55,
                node: 0,
                position: saw_pos + DVec3::new(0.25, 0.0, 0.0),
                velocity: DVec3::ZERO,
                mass: 10.0,
                radius: 0.12,
                is_timber: true,
            },
        ];
        let out = mw.step(&c, poses_up);
        n_react += out.reactions.iter().filter(|r| r.entity == 99).count();
        n_saw += out.saw_hits.len();
        n_strike += out.strikes.iter().filter(|s| s.cam_id == cam).count();
        if n_react > 0 && n_saw > 0 && n_strike > 0 {
            break;
        }
    }
    assert!(
        n_react > 0 && n_saw > 0 && n_strike > 0,
        "preconditions live: reactions {n_react}, saw hits {n_saw}, strikes {n_strike}"
    );
    let bits = |mw: &MechWorld, id: MechId| {
        let p = mw.part(id).unwrap();
        (p.speed.to_bits(), p.angle.to_bits())
    };
    let (a_bits, c_bits) = (bits(&mw, a), bits(&mw, c_axle));
    let rope_bits = (
        mw.part(winch).unwrap().rope_out.to_bits(),
        mw.part(winch).unwrap().tension.to_bits(),
    );
    // Park entity 77 only; keep cranking the world side.
    let poses_parked = |_: u32, _: u32| None::<HostPose>;
    let (mut p_react, mut p_saw, mut p_strike) = (0usize, 0usize, 0usize);
    for _ in 0..120 {
        let drum = mw.part(winch).unwrap().world_pos;
        let rope = mw.part(winch).unwrap().rope_out;
        let saw_pos = mw.part(saw).unwrap().world_pos;
        c.bodies = vec![
            BodyProbe {
                entity: 99,
                node: 0,
                position: drum + DVec3::new(0.0, -(rope + 0.05), 0.0),
                velocity: DVec3::ZERO,
                mass: 50.0,
                radius: 0.2,
                is_timber: false,
            },
            BodyProbe {
                entity: 55,
                node: 0,
                position: saw_pos + DVec3::new(0.25, 0.0, 0.0),
                velocity: DVec3::ZERO,
                mass: 10.0,
                radius: 0.12,
                is_timber: true,
            },
        ];
        let out = mw.step(&c, poses_parked);
        p_react += out.reactions.len();
        p_saw += out.saw_hits.len();
        p_strike += out.strikes.len();
    }
    assert_eq!(bits(&mw, a), a_bits, "world axle bit-frozen while parked");
    assert_eq!(bits(&mw, c_axle), c_bits, "saw axle bit-frozen while parked");
    assert_eq!(
        (
            mw.part(winch).unwrap().rope_out.to_bits(),
            mw.part(winch).unwrap().tension.to_bits()
        ),
        rope_bits,
        "winch rope_out/tension bit-unchanged while parked"
    );
    assert_eq!(p_react, 0, "no reactions emitted for the frozen island");
    assert_eq!(p_saw, 0, "no saw hits while frozen");
    assert_eq!(p_strike, 0, "no cam strikes while frozen");
}

/// Item 3: mate C swinging around anchor A at constant radius (and C's axis
/// parallel throughout) preserves every anchor-relative invariant, yet C's
/// mesh to non-anchor mate B geometrically breaks. The island must rebuild.
#[test]
fn swing_arm_orbiting_anchor_rebuilds_island() {
    let mut mw = MechWorld::new();
    let a = mw.mount_axle(MountHost::Entity(10, 0), DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let b = mw.mount_axle(
        MountHost::Entity(10, 0),
        DVec3::new(0.24, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    let c_axle = mw.mount_axle(
        MountHost::Entity(11, 0),
        DVec3::new(0.48, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    for axle in [a, b, c_axle] {
        mw.attach_to_axle(
            axle,
            MechKind::Gear {
                radius: 0.12,
                teeth: 12,
            },
            0.0,
        )
        .unwrap();
    }
    let tick = std::cell::Cell::new(0usize);
    let poses = |e: u32, _n: u32| {
        let (pos, yaw) = match e {
            10 => (DVec3::ZERO, 0.0),
            11 => (DVec3::ZERO, (tick.get() as f64).to_radians()),
            _ => return None,
        };
        Some(HostPose {
            position: pos,
            orientation: DQuat::from_axis_angle(DVec3::Z, yaw),
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
        })
    };
    let c = ctx(1.0 / 60.0);
    mw.step(&c, poses);
    assert_eq!(mw.islands.len(), 1, "A-B-C gear chain is one island");
    let builds0 = mw.island_builds;
    // Swing C around A: A-C distance stays 0.48 m, C's axis stays Z, but
    // C-B grows past mesh tolerance within a few degrees.
    for _ in 0..40 {
        tick.set(tick.get() + 1);
        mw.step(&c, poses);
    }
    assert!(
        mw.island_builds > builds0,
        "orbiting swing arm: island rebuilt {} times (C-B mesh geometrically \
         broken by ~7°, rebuild must have fired)",
        mw.island_builds - builds0
    );
}

/// Item 5: tick-start sampling leaks energy on adversarial walking paths
/// (forward jump up the flank sampled where dlift/dθ≈0, then a fine
/// backward walk recovering the potential). Interval-exact sampling must
/// net ≤1% of m·g·h over the whole walk.
#[test]
fn cam_walking_slew_mints_no_energy() {
    let (lift_m, mass, g) = (0.35, 12.0, 9.806_65);
    let mgh = mass * g * lift_m;
    let dt = 1.0 / 60.0;
    let (mut peak, mut load_work, mut strike_e) = (0.0f64, 0.0f64, 0.0f64);
    let mut advance = |theta: f64, dtheta: f64, peak: &mut f64, work: &mut f64, se: &mut f64| {
        let (_lift, p, tau, strike) = cam_step(*peak, theta, dtheta / dt, dt, lift_m, mass, g);
        *peak = p;
        *work += tau * dtheta;
        if let Some((energy, _)) = strike {
            *se += energy;
        }
    };
    for _ in 0..20 {
        // Forward jump of 0.5 rad in one tick, then walk back in 0.05 steps.
        advance(0.0, 0.5, &mut peak, &mut load_work, &mut strike_e);
        for i in (0..10).rev() {
            advance(i as f64 * 0.05, -0.05, &mut peak, &mut load_work, &mut strike_e);
        }
    }
    assert!(
        load_work + strike_e <= 0.01 * mgh,
        "walking minted energy: load work {load_work:.3} J + strikes {strike_e:.3} J \
         (m·g·h = {mgh:.2} J)"
    );
}

/// Item 6: same-tick remove+replace of a gear (same radius, different teeth)
/// must not reuse the stale drivetrain ratio — `ElemKey::Gear` is pair-only
/// and gear inertia ignores teeth, so the reuse stamp needs the ratio.
#[test]
fn gear_replace_same_radius_new_teeth_rebuilds_with_new_ratio() {
    let mut mw = MechWorld::new();
    let a = mw.mount_axle(MountHost::World, DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let b = mw.mount_axle(
        MountHost::World,
        DVec3::new(0.24, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    mw.attach_to_axle(
        a,
        MechKind::Gear {
            radius: 0.12,
            teeth: 12,
        },
        0.0,
    )
    .unwrap();
    let gear_b = mw
        .attach_to_axle(
            b,
            MechKind::Gear {
                radius: 0.12,
                teeth: 12,
            },
            0.0,
        )
        .unwrap();
    let crank = mw
        .attach_to_axle(a, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    for _ in 0..120 {
        mw.step(&c, |_, _| None::<HostPose>);
    }
    let (w1, w2) = (mw.part(a).unwrap().speed, mw.part(b).unwrap().speed);
    assert!(w1 > 1.0 && (w2 + w1).abs() < 0.2, "12T/12T at −1: {w1}, {w2}");
    // Same-tick remove + replace: 12T → 24T at the same pitch radius.
    assert!(mw.remove_part(gear_b));
    mw.attach_to_axle(
        b,
        MechKind::Gear {
            radius: 0.12,
            teeth: 24,
        },
        0.0,
    )
    .expect("replacement gear attaches");
    for _ in 0..180 {
        mw.step(&c, |_, _| None::<HostPose>);
    }
    let (w1, w2) = (mw.part(a).unwrap().speed, mw.part(b).unwrap().speed);
    assert!(w1 > 1.0, "cranked shaft turns: {w1}");
    assert!(
        (w2 + 0.5 * w1).abs() < 0.2,
        "new 12T/24T ratio −0.5 after replace: w1={w1}, w2={w2} (stale stamp would keep −1)"
    );
}

/// Item 2 evidence (round-1 red): worst-of-5 unrelated-mount tick over a
/// settled 200-axle island, with builds deltas recorded. Round-0's
/// best-of-5 masked ~18 ms worst ticks; the reviewer measured full-suite
/// ratio 8.08 vs 5.06 solo. This test is replaced by deterministic count
/// pins in the fix (see ADR round-1 addendum).
#[test]
fn unrelated_mount_worst_tick_and_builds_are_recorded() {
    let (mut mw, crank) = gear_chain(200);
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    mw.step(&c, |_, _| None::<HostPose>);
    let mut samples = Vec::new();
    for k in 0..5 {
        mw.mount_axle(
            MountHost::World,
            DVec3::new(500.0 + 50.0 * k as f64, 500.0, 0.0),
            DVec3::Z,
            0.04,
            0.8,
        );
        let builds_before = mw.island_builds;
        let started = Instant::now();
        mw.step(&c, |_, _| None::<HostPose>);
        samples.push(started.elapsed().as_secs_f64() * 1e3);
        assert!(
            mw.island_builds - builds_before <= 1,
            "mount built {} islands (want ≤1)",
            mw.island_builds - builds_before
        );
    }
    let worst = samples.iter().copied().reduce(f64::max).unwrap();
    eprintln!("item2 worst-of-5 unrelated-mount ms: {samples:?} worst={worst:.2}");
    assert!(
        worst < 5.0,
        "worst unrelated-mount tick {worst:.2} ms exceeds 5 ms budget (samples {samples:?})"
    );
}
