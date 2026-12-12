//! Hosts that move under a machine (mech #3): topology follows the hosts' poses, and
//! every host frame in a cross-host island takes its own reaction.
use super::tests::ctx;
use super::*;
use creeer_math::glam::{DQuat, DVec3};

fn pose_at(origin: DVec3) -> HostPose {
    HostPose {
        position: origin,
        orientation: DQuat::IDENTITY,
        velocity: DVec3::ZERO,
        angular_velocity: DVec3::ZERO,
    }
}

/// An axle bolted mid-structure tracks its own joint, not joint 0's frame: as the
/// beam sags and turns at the far joint, the mount follows that joint (mech #4).
#[test]
fn mounted_axle_tracks_its_structure_node() {
    let mut mw = MechWorld::new();
    // Far joint (node 8) of a 6 m beam: sagged 5 cm, turned 10° about Z.
    let tilt = DQuat::from_axis_angle(DVec3::Z, 10.0f64.to_radians());
    let node_pos = DVec3::new(6.0, -0.05, 0.0);
    let far = MountHost::Entity(20, 8);
    let axle = mw.mount_axle(far, DVec3::new(0.0, 0.1, 0.0), DVec3::X, 0.04, 0.8);
    let poses = |e: u32, node: u32| match (e, node) {
        (20, 8) => Some(HostPose {
            position: node_pos,
            orientation: tilt,
            velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
        }),
        (20, _) => Some(HostPose::default()),
        _ => None,
    };
    mw.step(&ctx(1.0 / 60.0), poses);
    let p = mw.part(axle).unwrap();
    let want_pos = node_pos + tilt * DVec3::new(0.0, 0.1, 0.0);
    let want_axis = (tilt * DVec3::X).normalize();
    assert!(
        (p.world_pos - want_pos).length() < 0.001,
        "axle sits on its joint: got {}, want {want_pos}",
        p.world_pos
    );
    assert!(
        p.world_axis.dot(want_axis) > 0.999_999,
        "axle axis turned with its joint: got {}",
        p.world_axis
    );
    // The node-0 frame prediction (0, 0.1, 0) is metres away: tracking is per-node.
    assert!((p.world_pos - DVec3::new(0.0, 0.1, 0.0)).length() > 1.0);
}

/// Two gearboxes bolted to separate frames: slid into mesh distance, the gears engage
/// with no mount/unlink in between (topology follows host poses, not edit flags).
#[test]
fn gear_mesh_forms_when_hosts_move_into_mesh() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::Entity(10, 0), DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    let a2 = mw.mount_axle(
        MountHost::Entity(11, 0),
        DVec3::new(0.9, 0.0, 0.0),
        DVec3::Z,
        0.04,
        0.8,
    );
    // 12T (r=0.12) to 24T (r=0.24): mesh at centre distance 0.36 m, ratio -0.5.
    mw.attach_to_axle(
        a1,
        MechKind::Gear {
            radius: 0.12,
            teeth: 12,
        },
        0.0,
    )
    .unwrap();
    mw.attach_to_axle(
        a2,
        MechKind::Gear {
            radius: 0.24,
            teeth: 24,
        },
        0.0,
    )
    .unwrap();
    let crank = mw
        .attach_to_axle(a1, MechKind::Crank { arm_radius: 0.30 }, 0.3)
        .unwrap();
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    // Frame 11 sits 0.9 m away: no mesh, output stays still while the input spins.
    let poses_far = |e: u32, _node: u32| match e {
        10 => Some(pose_at(DVec3::ZERO)),
        11 => Some(pose_at(DVec3::ZERO)),
        _ => None,
    };
    for _ in 0..60 {
        mw.step(&c, poses_far);
    }
    assert!(
        mw.part(a2).unwrap().speed.abs() < 0.05,
        "far frames: output idle, got {}",
        mw.part(a2).unwrap().speed
    );
    assert!(
        mw.part(a1).unwrap().speed > 3.0,
        "cranked input spins: {}",
        mw.part(a1).unwrap().speed
    );
    // Slide frame 11's gearbox into mesh (its local mount is 0.9 m out, so the frame
    // origin goes to x = 0.36 - 0.9): the mesh forms on the next steps alone.
    let poses_mesh = |e: u32, _node: u32| match e {
        10 => Some(pose_at(DVec3::ZERO)),
        11 => Some(pose_at(DVec3::new(-0.54, 0.0, 0.0))),
        _ => None,
    };
    for _ in 0..120 {
        mw.step(&c, poses_mesh);
    }
    let w1 = mw.part(a1).unwrap().speed;
    let w2 = mw.part(a2).unwrap().speed;
    assert!(
        (w2 + 0.5 * w1).abs() < 0.2,
        "meshed by motion alone: w1={w1}, w2={w2} (want w2 = -0.5 w1)"
    );
}

/// A belt has a length: carry one frame 2 m away and the belt can no longer span the
/// pulleys, so it stops driving the far axle (no driving through empty air).
#[test]
fn belt_stops_transmitting_when_hosts_separate() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::Entity(10, 0), DVec3::ZERO, DVec3::Z, 0.04, 0.6);
    let a2 = mw.mount_axle(
        MountHost::Entity(11, 0),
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
    let mut c = ctx(1.0 / 60.0);
    c.cranks.push((crank, 1.0));
    mw.link_belt(p1, p2, 300.0, 0.45).unwrap();
    // Both frames at their origins: belt drives a2 with a1.
    let poses_home = |e: u32, _node: u32| match e {
        10 | 11 => Some(pose_at(DVec3::ZERO)),
        _ => None,
    };
    for _ in 0..90 {
        mw.step(&c, poses_home);
    }
    let w2 = mw.part(a2).unwrap().speed;
    assert!(w2 > 3.0, "belted output spins: {w2}");
    // Carry frame 11 two metres east: the belt cannot span it any more.
    let poses_far = |e: u32, _node: u32| match e {
        10 => Some(pose_at(DVec3::ZERO)),
        11 => Some(pose_at(DVec3::new(2.0, 0.0, 0.0))),
        _ => None,
    };
    for _ in 0..900 {
        mw.step(&c, poses_far);
    }
    let w2_after = mw.part(a2).unwrap().speed;
    assert!(
        w2_after.abs() < 0.2,
        "separated frames: output decays under bearing friction alone, got {w2_after}"
    );
}

/// REVIEW-2 #4: a lone axle carried >1 mm/tick makes its island stale every
/// tick. That must rebuild that island alone, not every island in the world:
/// with 2000 lone axles and one mover, 120 ticks at 2 mm/tick may build the
/// mover's island ~120 times, not ~120×2000. (Before the narrow fix this
/// counted 240,000 builds and dominated the tick.)
#[test]
fn moving_host_rebuilds_only_its_own_island() {
    use std::cell::Cell;
    let mut mw = MechWorld::new();
    // 1999 static lone axles on a 20 m grid (no edges between them).
    for i in 0..1999u32 {
        let x = (i % 50) as f64 * 20.0;
        let y = (i / 50) as f64 * 20.0;
        mw.mount_axle(MountHost::World, DVec3::new(x, y, 0.0), DVec3::Z, 0.04, 0.8);
    }
    // One lone axle on a carried frame, far from the grid.
    let mover = mw.mount_axle(MountHost::Entity(77, 0), DVec3::ZERO, DVec3::Z, 0.04, 0.8);
    // Initial build, then measure only the moving ticks.
    let tick = Cell::new(0usize);
    let poses = |e: u32, _node: u32| match e {
        77 => Some(pose_at(DVec3::new(
            5_000.0 + 0.002 * tick.get() as f64,
            0.0,
            0.0,
        ))),
        _ => None,
    };
    let c = ctx(1.0 / 60.0);
    mw.step(&c, &poses);
    mw.island_builds = 0;
    let started = std::time::Instant::now();
    for _ in 0..120 {
        tick.set(tick.get() + 1);
        mw.step(&c, &poses);
    }
    let elapsed = started.elapsed();
    let builds = mw.island_builds;
    eprintln!("moving-host: {builds} island builds in 120 ticks over 2000 axles ({elapsed:?})");
    assert!(
        builds <= 240,
        "one moving lone axle rebuilt {builds} islands in 120 ticks (want <= 240: \
         its own island per tick, not the whole world)"
    );
    assert!(
        elapsed.as_secs() < 5,
        "120 moving-host ticks took {elapsed:?}"
    );
    // The mover still tracks its carried frame.
    let p = mw.part(mover).unwrap();
    assert!(
        (p.world_pos.x - (5_000.0 + 0.002 * 120.0)).abs() < 1e-9,
        "mover followed its frame: {}",
        p.world_pos
    );
}

/// A belt joining two entity frames loads both mounts: the housing reaction is split
/// per axle into its own host frame, not dumped on the first frame found. Both
/// shares are pinned (magnitude and sign) against the drivetrain equations at the
/// slipping steady state, not merely sampled for non-zero torque:
///
/// - three crank entries drive the driver past the belt's capstan capacity
///   `C = belt_capacity(pretension, r_a, π, μ)` (the a-side pulley radius, the
///   torque the belt element limits on its first node), so the belt slips and
///   its torque on the driver is exactly `C`;
/// - the driven axle is braked solid (4000 N·m ≫ C), so it stays at rest and
///   the belt keeps slipping against it;
/// - per-node torque balance at steady speed then fixes each housing
///   reaction (`reaction_on` = −(housing-element torques + applied torque) on
///   that node, along the shaft axis ẑ): on the driver, crank − C − bearing
///   friction = 0 gives R₁ = −C·ẑ; on the driven axle the belt delivers only
///   its forward efficiency share ηC (the slipping belt element's output
///   torque is `through(η)/ratio · C`, ratio 1 here), so belt − brake −
///   bearing = 0 gives R₂ = +ηC·ẑ (the brake/bearing split on that frame
///   cancels). The shares sum to −(1−η)C·ẑ: the difference is the belt's
///   slip loss, booked as heat where the belt slides.
#[test]
fn cross_host_island_reacts_on_both_hosts() {
    let mut mw = MechWorld::new();
    let a1 = mw.mount_axle(MountHost::Entity(10, 0), DVec3::ZERO, DVec3::Z, 0.04, 0.6);
    let a2 = mw.mount_axle(
        MountHost::Entity(11, 0),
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
    mw.toggle_brake(a2);
    let mut c = ctx(1.0 / 60.0);
    // Three hands on the crank: ~120 N·m at stall, past the belt's capacity
    // below, so the settled state is the slipping one the derivation assumes.
    for _ in 0..3 {
        c.cranks.push((crank, 1.0));
    }
    let poses = |e: u32, _node: u32| match e {
        10 | 11 => Some(pose_at(DVec3::ZERO)),
        _ => None,
    };
    // Settle to the slipping steady state, then average both frames'
    // reactions over two more seconds (the discrete solve breathes a
    // little around the equilibrium; the mean is the pinned quantity).
    for _ in 0..600 {
        mw.step(&c, poses);
    }
    let (mut sum1, mut sum2, mut n1, mut n2) = (DVec3::ZERO, DVec3::ZERO, 0, 0);
    for _ in 0..120 {
        let out = mw.step(&c, poses);
        for r in &out.reactions {
            if r.entity == 10 {
                sum1 += r.torque;
                n1 += 1;
            }
            if r.entity == 11 {
                sum2 += r.torque;
                n2 += 1;
            }
        }
    }
    assert!(
        n1 > 0 && n2 > 0,
        "both frames react every tick ({n1}, {n2})"
    );
    let (r1, r2) = (sum1 / n1 as f64, sum2 / n2 as f64);
    // Regime witnesses: the derivation's premises, checked not assumed.
    assert!(
        mw.belts().next().expect("the belt").slipping,
        "the belt is slipping at capacity"
    );
    assert!(
        mw.part(a2).unwrap().speed.abs() < 1e-3,
        "the braked driven axle is locked: {}",
        mw.part(a2).unwrap().speed
    );
    assert!(
        mw.part(a1).unwrap().speed > 1.0,
        "the slipping driver spins: {}",
        mw.part(a1).unwrap().speed
    );
    let cap = creeer_mech::belt_capacity(300.0, 0.2, std::f64::consts::PI, 0.45);
    let eta = super::topology::BELT_EFFICIENCY;
    let tol = 1.0 + 0.02 * cap;
    assert!(
        (r1 + DVec3::Z * cap).length() < tol,
        "driver frame feels -C ẑ: got {r1}, want {} (C={cap:.2})",
        -DVec3::Z * cap
    );
    assert!(
        (r2 - DVec3::Z * (eta * cap)).length() < tol,
        "driven frame feels +ηC ẑ: got {r2}, want {} (ηC={:.2})",
        DVec3::Z * (eta * cap),
        eta * cap
    );
    assert!(
        (r1 + r2 + DVec3::Z * ((1.0 - eta) * cap)).length() < tol,
        "the shares differ by the belt slip loss (1-η)C: {} + {}",
        r1,
        r2
    );
}
