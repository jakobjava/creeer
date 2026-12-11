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

/// A belt joining two entity frames loads both mounts: the housing reaction is split
/// per axle into its own host frame, not dumped on the first frame found.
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
    c.cranks.push((crank, 1.0));
    let poses = |e: u32, _node: u32| match e {
        10 | 11 => Some(pose_at(DVec3::ZERO)),
        _ => None,
    };
    let mut reacted = [false, false];
    // Watch while the crank still leans on the belt (its Hill torque falls to zero at
    // top cadence): the reaction is live early, quiet once free-spinning.
    for _ in 0..60 {
        let out = mw.step(&c, poses);
        for r in &out.reactions {
            if r.entity == 10 && r.torque.length_squared() > 1e-6 {
                reacted[0] = true;
            }
            if r.entity == 11 && r.torque.length_squared() > 1e-6 {
                reacted[1] = true;
            }
        }
    }
    assert!(
        reacted[0] && reacted[1],
        "both frames feel the drive reaction, got {reacted:?}"
    );
}
