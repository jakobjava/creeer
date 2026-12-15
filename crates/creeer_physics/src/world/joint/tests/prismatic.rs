//! Prismatic and fixed joints against mechanics: a slider falling along its axis under
//! gravity, held sideways across it, travel stops without gaining energy, a fixed pair
//! carried rigid, both solvers' holds, the round-1 position-sweep settle, and save round-trip.

use super::{DT, G, ball};
use crate::world::World;
use crate::world::joint::{Joint, Kind};
use creeer_math::glam::{DQuat, DVec3};

/// A joint from `a` to `b` (or the world) at `at`, axis `axis`, reference `reference`.
fn join(
    world: &mut World,
    sides: (usize, Option<usize>),
    frame: (DVec3, DVec3, DVec3),
    kind: Kind,
) -> usize {
    let joint = Joint::new(world, ((sides.0, 0), sides.1.map(|b| (b, 0))), frame, kind);
    world.join(joint)
}

/// The joint's two points in the world (m) and its two frame orientations.
fn points_frames(world: &World, j: usize) -> (DVec3, DVec3, DQuat, DQuat) {
    let joint = &world.joints()[j];
    let point = |side: Option<(usize, usize)>, local: DVec3| match side {
        Some((b, n)) => {
            let s = &world.bodies[b].structure;
            s.position[n] + s.orientation[n] * local
        }
        None => local,
    };
    let frame = |side: Option<(usize, usize)>, local: DQuat| match side {
        Some((b, n)) => world.bodies[b].structure.orientation[n] * local,
        None => local,
    };
    (
        point(Some(joint.a), joint.at_a),
        point(joint.b, joint.at_b),
        frame(Some(joint.a), joint.frame_a),
        frame(joint.b, joint.frame_b),
    )
}

/// The relative turn of a joint's frames (rad) and its gap split along/perpendicular to
/// A's axis (m): gap is centre_b - centre_a, as the joint definitions use it.
fn measured(world: &World, j: usize) -> (f64, f64, f64) {
    let (pa, pb, fa, fb) = points_frames(world, j);
    let axis = fa * DVec3::X;
    let gap = pb - pa;
    let along = gap.dot(axis);
    let perp = (gap - axis * along).length();
    let turn = crate::so3::log(fb * fa.conjugate()).length();
    (turn, perp, along)
}

#[test]
fn a_prismatic_falls_along_its_axis_like_a_free_body() {
    let mut world = World::new(DT);
    let bob = ball(&mut world, DVec3::ZERO, 1.0);
    // A spin the slider must take out: its frames may not turn relative to each other.
    world.bodies[bob].structure.angular_velocity[0] = DVec3::new(0.7, -0.4, 1.1);
    let j = join(
        &mut world,
        (bob, None),
        (DVec3::ZERO, DVec3::Y, DVec3::Z),
        Kind::Prismatic { range: None },
    );
    let start_energy = world.energy();
    let (mut perp_max, mut turn_max, mut highest) = (0.0f64, 0.0f64, start_energy);
    for _ in 0..60 {
        world.step();
        let (turn, perp, _) = measured(&world, j);
        perp_max = perp_max.max(perp);
        turn_max = turn_max.max(turn);
        highest = highest.max(world.energy());
    }
    // One second of free fall along the axis: 1/2 * g * t^2 with g = 9.80665 m/s^2.
    let fall = -world.bodies[bob].structure.position[0].y;
    let analytic = 0.5 * G;
    assert!(
        (fall / analytic - 1.0).abs() < 0.10,
        "dropped {fall} of {analytic} m"
    );
    assert!(perp_max <= 1e-3, "sideways {perp_max} m");
    assert!(turn_max <= 1e-3, "turned {turn_max} rad");
    // Energy never rises by over 1% of the fall's final kinetic energy (1/2*m*(g*t)^2).
    let allowed = start_energy + 0.01 * 0.5 * G * G;
    assert!(
        highest <= allowed,
        "energy {highest} J over {start_energy} J"
    );
}

#[test]
fn a_prismatic_holds_sideways_under_gravity_across_its_axis() {
    let mut world = World::new(DT);
    let bob = ball(&mut world, DVec3::ZERO, 1.0);
    world.bodies[bob].structure.angular_velocity[0] = DVec3::new(-0.5, 0.9, 0.3);
    let j = join(
        &mut world,
        (bob, None),
        (DVec3::ZERO, DVec3::X, DVec3::Y),
        Kind::Prismatic { range: None },
    );
    let (mut along_max, mut perp_max, mut turn_max) = (0.0f64, 0.0f64, 0.0f64);
    for _ in 0..120 {
        world.step();
        let (turn, perp, along) = measured(&world, j);
        along_max = along_max.max(along.abs());
        perp_max = perp_max.max(perp);
        turn_max = turn_max.max(turn);
    }
    assert!(along_max <= 2e-3, "drifted {along_max} m along its axis");
    assert!(perp_max <= 1e-3, "sideways {perp_max} m");
    assert!(turn_max <= 1e-3, "turned {turn_max} rad");
}

#[test]
fn a_prismatic_travel_stop_holds_without_gaining_energy() {
    let mut world = World::new(DT);
    let bob = ball(&mut world, DVec3::ZERO, 1.0);
    world.bodies[bob].structure.velocity[0] = DVec3::X;
    let j = join(
        &mut world,
        (bob, None),
        (DVec3::ZERO, DVec3::X, DVec3::Y),
        Kind::Prismatic {
            range: Some((-0.1, 0.1)),
        },
    );
    let kinetic = |world: &World| world.bodies[bob].structure.node_energy().0;
    let start_kinetic = kinetic(&world);
    let (mut lo, mut hi, mut perp_max, mut kinetic_max) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for _ in 0..120 {
        world.step();
        let x = world.bodies[bob].structure.position[0].x;
        lo = lo.min(x);
        hi = hi.max(x);
        perp_max = perp_max.max(measured(&world, j).1);
        kinetic_max = kinetic_max.max(kinetic(&world));
    }
    assert!(hi <= 0.1 + 1e-3, "travelled to {hi} m past its +0.1 m stop");
    assert!(
        lo >= -0.1 - 1e-3,
        "travelled to {lo} m past its -0.1 m stop"
    );
    assert!(perp_max <= 1e-3, "sideways {perp_max} m");
    assert!(
        kinetic_max <= 1.01 * start_kinetic,
        "KE {kinetic_max} over {start_kinetic} J"
    );
}

#[test]
fn a_fixed_joint_holds_a_drifting_pair_rigid() {
    let mut world = World::new(DT);
    let a = ball(&mut world, DVec3::ZERO, 1.0);
    let b = ball(&mut world, DVec3::new(0.4, 0.0, 0.0), 2.0);
    // Joined as they stand, then set drifting/turning inconsistently: carried rigid.
    let j = join(
        &mut world,
        (b, Some(a)),
        (DVec3::new(0.2, 0.0, 0.0), DVec3::X, DVec3::Y),
        Kind::Fixed,
    );
    world.bodies[a].structure.velocity[0] = DVec3::ZERO;
    world.bodies[a].structure.angular_velocity[0] = DVec3::new(0.0, 0.0, 0.5);
    world.bodies[b].structure.velocity[0] = DVec3::new(0.0, 1.0, 0.3);
    world.bodies[b].structure.angular_velocity[0] = DVec3::new(0.3, 0.0, -0.4);
    let centre = |world: &World| {
        world.bodies[b].structure.position[0] - world.bodies[a].structure.position[0]
    };
    let start = centre(&world).length();
    let (mut dist_max, mut turn_max, mut perp_max, mut along_max) =
        (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for _ in 0..120 {
        world.step();
        dist_max = dist_max.max((centre(&world).length() - start).abs());
        let (turn, perp, along) = measured(&world, j);
        turn_max = turn_max.max(turn);
        perp_max = perp_max.max(perp);
        along_max = along_max.max(along.abs());
    }
    assert!(dist_max <= 1e-3, "centres changed by {dist_max} m");
    assert!(turn_max <= 1e-3, "turned {turn_max} rad");
    assert!(perp_max <= 1e-3, "joint gap sideways {perp_max} m");
    assert!(along_max <= 1e-3, "joint gap along {along_max} m");
}

/// A stiff steel beam (two nodes, one member) as a deformable body: a group holding it
/// takes the implicit solver, so these joints are stepped by `joint/rows.rs` there.
fn beam_world() -> (World, usize) {
    use crate::structure::section::STEEL_S235;
    use crate::structure::{Section, StructureBuilder};
    let mut b = StructureBuilder::new();
    let front = b.node(DVec3::ZERO);
    let rear = b.node(DVec3::new(0.6, 0.0, 0.0));
    b.beam(front, rear, Section::round_tube(0.08, 0.004), STEEL_S235);
    let mut structure = b.build();
    structure.gravity = DVec3::ZERO;
    structure.splits = false;
    let mut world = World::new(DT);
    let beam = world.add(crate::world::Body::structure(structure, DT));
    (world, beam)
}

#[test]
fn a_fixed_joint_holds_on_the_implicit_solver_too() {
    let (mut world, beam) = beam_world();
    let bob = ball(&mut world, DVec3::ZERO, 1.0);
    world.bodies[bob].structure.gravity = DVec3::ZERO;
    world.bodies[bob].structure.velocity[0] = DVec3::new(0.0, 0.8, 0.0);
    world.bodies[bob].structure.angular_velocity[0] = DVec3::new(0.0, 0.0, 1.0);
    let j = join(
        &mut world,
        (bob, Some(beam)),
        (DVec3::ZERO, DVec3::Z, DVec3::X),
        Kind::Fixed,
    );
    let (mut gap_max, mut turn_max) = (0.0f64, 0.0f64);
    for _ in 0..60 {
        world.step();
        let (pa, pb, _, _) = points_frames(&world, j);
        gap_max = gap_max.max((pb - pa).length());
        turn_max = turn_max.max(measured(&world, j).0);
    }
    assert!(gap_max <= 1e-3, "joint points opened {gap_max} m");
    assert!(turn_max <= 1e-3, "turned {turn_max} rad");
}

#[test]
fn a_prismatic_holds_perpendicular_on_the_implicit_solver_too() {
    let (mut world, beam) = beam_world();
    let bob = ball(&mut world, DVec3::ZERO, 1.0);
    world.bodies[bob].structure.gravity = DVec3::ZERO;
    world.bodies[bob].structure.velocity[0] = DVec3::new(1.0, 0.5, 0.0);
    world.bodies[bob].structure.angular_velocity[0] = DVec3::new(0.0, 0.0, 1.0);
    // Along the beam's own direction: free to slide, held perpendicular and unturned.
    let j = join(
        &mut world,
        (bob, Some(beam)),
        (DVec3::ZERO, DVec3::X, DVec3::Y),
        Kind::Prismatic { range: None },
    );
    let (mut perp_max, mut turn_max) = (0.0f64, 0.0f64);
    for _ in 0..60 {
        world.step();
        let (turn, perp, _) = measured(&world, j);
        perp_max = perp_max.max(perp);
        turn_max = turn_max.max(turn);
    }
    assert!(perp_max <= 1e-3, "sideways {perp_max} m");
    assert!(turn_max <= 1e-3, "turned {turn_max} rad");
}

#[test]
fn prismatic_and_fixed_joints_round_trip_through_a_save() {
    let mut world = World::new(DT);
    let (a, b, c) = (
        ball(&mut world, DVec3::ZERO, 1.0),
        ball(&mut world, DVec3::new(1.0, 0.0, 0.0), 1.0),
        ball(&mut world, DVec3::new(2.0, 0.0, 0.0), 1.0),
    );
    join(
        &mut world,
        (a, Some(b)),
        (DVec3::new(0.5, 0.0, 0.0), DVec3::X, DVec3::Y),
        Kind::Prismatic {
            range: Some((-0.1, 0.25)),
        },
    );
    join(
        &mut world,
        (a, None),
        (DVec3::ZERO, DVec3::Y, DVec3::Z),
        Kind::Prismatic { range: None },
    );
    join(
        &mut world,
        (b, Some(c)),
        (DVec3::new(1.5, 0.0, 0.0), DVec3::Z, DVec3::X),
        Kind::Fixed,
    );
    for _ in 0..10 {
        world.step();
    }
    let bytes = world.to_bytes();
    let loaded = World::from_bytes(&bytes).unwrap();
    assert_eq!(loaded.joints(), world.joints());
    assert_eq!(loaded.to_bytes(), bytes);
    assert_eq!(
        loaded.joints()[0].kind,
        Kind::Prismatic {
            range: Some((-0.1, 0.25))
        }
    );
    assert_eq!(loaded.joints()[1].kind, Kind::Prismatic { range: None });
    assert_eq!(loaded.joints()[2].kind, Kind::Fixed);
}

#[test]
fn a_fixed_joint_settles_in_the_position_sweeps_it_is_measured_in() {
    // The point impulse rotates offset-armed bodies, so the angular correction must
    // act on post-impulse frames (as g3 did). Here the joint point sits 0.21 m from
    // each centre and B is turned 0.3 rad: one tick (stepping's 4x(6+16) sweeps) must
    // settle within this file's 1e-3 rad/m hold band. The stale-frame version left
    // 1.75e-3 rad (the mirror offset settles to 2.2e-5 either way).
    let mut world = World::new(DT);
    let a = ball(&mut world, DVec3::ZERO, 1.0);
    let b = ball(&mut world, DVec3::new(0.3, 0.0, 0.0), 1.0);
    for x in [a, b] {
        world.bodies[x].structure.gravity = DVec3::ZERO;
    }
    let j = join(
        &mut world,
        (b, Some(a)),
        (DVec3::new(0.15, 0.15, 0.0), DVec3::X, DVec3::Y),
        Kind::Fixed,
    );
    world.bodies[b].structure.orientation[0] = DQuat::from_rotation_z(0.3);
    let (initial_turn, _, _) = measured(&world, j);
    assert!(
        initial_turn > 0.1,
        "setup misaligned by only {initial_turn} rad"
    );
    world.step();
    let (pa, pb, _, _) = points_frames(&world, j);
    let (turn, _, _) = measured(&world, j);
    assert!(turn <= 1e-3, "turn residual {turn} rad after one tick");
    let gap = (pb - pa).length();
    assert!(gap <= 1e-3, "point gap {gap} m after one tick");
}

#[test]
fn a_prismatic_travel_stop_holds_on_the_implicit_solver_too() {
    let (mut world, beam) = beam_world();
    let bob = ball(&mut world, DVec3::ZERO, 1.0);
    world.bodies[bob].structure.gravity = DVec3::ZERO;
    world.bodies[bob].structure.velocity[0] = DVec3::X;
    let kind = Kind::Prismatic {
        range: Some((-0.1, 0.1)),
    };
    let j = join(
        &mut world,
        (bob, Some(beam)),
        (DVec3::ZERO, DVec3::X, DVec3::Y),
        kind,
    );
    let kinetic = |world: &World| {
        world
            .bodies
            .iter()
            .map(|b| b.structure.node_energy().0)
            .sum()
    };
    let start = kinetic(&world);
    let (mut lo, mut hi, mut perp_max, mut kinetic_max) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for _ in 0..120 {
        world.step();
        let (_, perp, s) = measured(&world, j);
        lo = lo.min(s);
        hi = hi.max(s);
        perp_max = perp_max.max(perp);
        kinetic_max = kinetic_max.max(kinetic(&world));
    }
    assert!(hi <= 0.1 + 1e-3, "along {hi} m past its +0.1 m stop");
    assert!(lo >= -0.1 - 1e-3, "along {lo} m past its -0.1 m stop");
    assert!(perp_max <= 1e-3, "sideways {perp_max} m");
    assert!(
        kinetic_max <= 1.01 * start,
        "KE {kinetic_max} J against {start} J"
    );
}
