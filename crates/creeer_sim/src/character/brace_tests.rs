//! Running into things: they come to it slowly on their arms, and what is light goes along.

use super::super::ragdoll::knocked;
use super::super::{Intent, body, injury::pushed_on, release, steer};
use super::*;
use creeer_physics::world::Body;
use creeer_physics::world::shape::StaticShape;

const DT: f64 = 1.0 / 60.0;

/// Level ground, and someone on it who runs along x, 2.5 m before the origin.
fn runner() -> (World, usize) {
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    world.static_friction = 0.6;
    let c = world.add(body(DVec3::new(-2.5, 0.0, 0.0), DVec3::Y, DT));
    (world, c)
}

/// They go `speed` for `steps`: the most their body's speed changed in a step by what it met
/// (m/s), and whether they were knocked down.
fn goes(world: &mut World, c: usize, speed: f64, steps: usize) -> (f64, bool) {
    let (mut most, mut down) = (0.0f64, false);
    let mut reactions = Vec::new();
    for _ in 0..steps {
        let act = Intent::walk(DVec3::X * speed, false);
        steer(world, c, act, (DVec3::Y, None), 0.0, &mut reactions);
        let before = world.bodies[c].structure.velocity[0];
        world.step();
        let motion = (before, pushed_on(&world.strut_pushes(), c));
        down |= knocked(world, c, DVec3::Y, motion);
        most = most.max(super::super::injury::jolt(world, c, motion).length());
        release(world, &mut reactions);
    }
    (most, down)
}

/// Run into at 4 m/s, a table's edge, a wall and a post stop them on their arms: what the body
/// strikes them with is a slow walk's. (4 m/s in one step without: knocked down.)
#[test]
fn who_runs_into_a_thing_stops_on_the_arms() {
    for (name, half, high) in [
        ("a table", DVec3::new(0.4, 0.04, 0.7), 0.88),
        ("a wall", DVec3::new(0.2, 1.5, 2.0), 1.5),
        ("a post", DVec3::new(0.1, 1.5, 0.1), 1.5),
    ] {
        for speed in [3.0, 4.0] {
            let (mut world, c) = runner();
            world.statics.push(StaticShape::Box {
                center: DVec3::new(half.x, high, 0.0),
                rotation: creeer_math::glam::DQuat::IDENTITY,
                half,
            });
            let (jolt, down) = goes(&mut world, c, speed, 180);
            let s = &world.bodies[c].structure;
            println!(
                "{name} at {speed}: jolted {jolt:.2} m/s, down {down}, at {}",
                s.position[0]
            );
            assert!(!down && jolt < 1.2, "{name}: {jolt} m/s in a step");
            assert!(s.position[0].x < 0.0, "through it: {}", s.position[0]);
            assert!(s.velocity[0].length() < 0.1, "still going");
        }
    }
}

/// A box of 8 kg is pushed along by who runs at it and goes on, no faster than they; one as
/// heavy as a bench (49 kg) and as high stays where it stands.
#[test]
fn what_is_light_goes_along_and_a_bench_stays() {
    for (mass, least, most) in [(8.0, 0.5, 9.0), (49.0, 0.0, 0.1)] {
        let (mut world, c) = runner();
        let shape = Shape::Box {
            half: DVec3::new(0.3, 0.45, 0.6),
        };
        let mut b = Body::rigid(shape, mass, DVec3::new(0.3, 0.451, 0.0), DT);
        b.friction = 0.5;
        let b = world.add(b);
        let mut fastest = 0.0f64;
        let mut down = false;
        for _ in 0..180 {
            down |= goes(&mut world, c, 4.0, 1).1;
            fastest = fastest.max(world.bodies[b].structure.velocity[0].x);
        }
        let went = world.bodies[b].structure.position[0].x - 0.3;
        println!("{mass} kg: went {went:.2} m, at most {fastest:.2} m/s, down {down}");
        assert!(!down && fastest < 4.0 && went >= least && went < most);
    }
}

/// What they walk past is no matter to them.
#[test]
fn who_walks_past_a_thing_goes_on() {
    let (mut world, c) = runner();
    world.statics.push(StaticShape::Box {
        center: DVec3::new(0.0, 1.0, 0.8),
        rotation: creeer_math::glam::DQuat::IDENTITY,
        half: DVec3::new(0.5, 1.0, 0.5),
    });
    goes(&mut world, c, 3.0, 120);
    let s = &world.bodies[c].structure;
    assert!(s.position[0].x > 2.0 && (s.velocity[0].x - 3.0).abs() < 0.05);
}

/// Straight at a trunk, a little off its middle, they stop there; slantwise along a wall, on.
#[test]
fn who_walks_at_a_trunk_is_not_led_round_it() {
    let (mut world, c) = runner();
    world.statics.push(StaticShape::Cylinder {
        center: DVec3::new(0.0, 1.5, 0.05),
        rotation: creeer_math::glam::DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2),
        radius: 0.2,
        length: 3.0,
    });
    goes(&mut world, c, 1.5, 300);
    let at = world.bodies[c].structure.position[0];
    println!("at {at}");
    assert!(at.x < -0.3 && at.z.abs() < 0.1, "led round: {at}");

    let (mut world, c) = runner();
    let turn = creeer_math::glam::DQuat::from_rotation_y(0.3);
    world.statics.push(StaticShape::Box {
        center: turn * DVec3::new(0.0, 1.0, 1.0),
        rotation: turn,
        half: DVec3::new(6.0, 1.0, 0.5),
    });
    goes(&mut world, c, 3.0, 200);
    let at = world.bodies[c].structure.position[0];
    println!("along to {at}");
    assert!(at.x > 1.0, "held at the wall: {at}");
}

/// Gliding on at a thing with nothing asked for, the legs brake for it as they do walking at it:
/// they come to it slowly, and the arms are not needed.
#[test]
fn who_glides_at_a_thing_comes_to_it_slowly() {
    let (mut world, c) = runner();
    world.statics.push(StaticShape::Box {
        center: DVec3::new(0.2, 1.0, 0.0),
        rotation: creeer_math::glam::DQuat::IDENTITY,
        half: DVec3::new(0.2, 1.0, 2.0),
    });
    let mut reactions = Vec::new();
    // (0.24 m from the body's front to it: with a walk's own stop, 1.4 m/s still has 0.6 there.)
    let s = &mut world.bodies[c].structure;
    (s.position[0].x, s.velocity[0].x) = (-0.24 - TORSO.x, 1.4);
    let (mut fastest, mut arms) = (0.0f64, false);
    for _ in 0..60 {
        let act = Intent {
            stopping: true,
            ..Intent::default()
        };
        steer(&mut world, c, act, (DVec3::Y, None), 0.0, &mut reactions);
        world.step();
        let s = &world.bodies[c].structure;
        if -s.position[0].x - TORSO.x < SHORT {
            fastest = fastest.max(s.velocity[0].x);
        }
        arms |= world.strut_pushes().len() > 1;
        release(&mut world, &mut reactions);
    }
    println!("{fastest:.2} m/s at it, arms {arms}");
    assert!(fastest < 0.45 && !arms, "{fastest} m/s, arms {arms}");
}

/// Slid at a table with a strip along its edge, the hands go to the table, not to the strip that
/// stands out nearer to them.
#[test]
fn the_arms_catch_on_the_sturdiest_thing_there() {
    let (mut world, c) = runner();
    let mut add = |half: DVec3, mass: f64, at: DVec3| {
        world.add(Body::rigid(Shape::Box { half }, mass, at, DT))
    };
    let table = add(
        DVec3::new(0.3, 0.05, 0.6),
        40.0,
        DVec3::new(0.32, 0.85, 0.0),
    );
    let strip = add(
        DVec3::new(0.01, 0.01, 0.2),
        11.0,
        DVec3::new(0.0, 0.92, 0.0),
    );
    let s = &mut world.bodies[c].structure;
    s.position[0].x = -0.35 - TORSO.x;
    let (x, v) = (s.position[0], DVec3::X * 3.0);
    s.velocity[0] = v;
    assert!(
        against(&mut world, c, (x, v, DVec3::Y)),
        "caught on the arms"
    );
    world.step();
    let went = |b: usize| world.bodies[b].structure.velocity[0].x;
    println!("table {:.3}, strip {:.3} m/s", went(table), went(strip));
    assert!(went(table) > 0.05 && went(strip) < 0.01);
}

/// What stands fast is come to slowly however light it is: a vice's screw standing out before a
/// bench (0.9 kg), walked into. (Passed over as a thing that goes along, it stopped them with 5 kN,
/// ADR-0156.)
#[test]
fn a_light_thing_that_stands_fast_is_not_walked_into() {
    let (mut world, c) = runner();
    let half = DVec3::new(0.09, 0.014, 0.014);
    let mut screw = Body::rigid(Shape::Box { half }, 0.9, DVec3::new(0.0, 0.8, 0.0), DT);
    let clamped = creeer_physics::structure::Support::Clamped;
    screw.structure.set_support(0, clamped);
    world.add(screw);
    let (jolt, down) = goes(&mut world, c, 1.5, 180);
    let at = world.bodies[c].structure.position[0].x;
    println!("jolted {jolt:.2} m/s, down {down}, at {at:.2}");
    assert!(jolt < 0.45 && !down, "jolted {jolt} m/s");
    assert!(at < -0.09 - TORSO.z, "went through it: {at}");
}
