//! The ground under the feet (`footprint.rs`): a deck's gaps spanned walking and standing, a
//! sleeper across the way stepped over, a plank along it walked on.

use super::*;
use creeer_physics::world::shape::StaticShape;

const DT: f64 = 1.0 / 60.0;

/// Level ground at y = 0 and, from x = 1 m, *bridge_demo*'s deck fixed on it: three stringers
/// along x (75 mm wide, 150 mm deep, 0.4 m apart) and boards across them, 150 mm wide every
/// 250 mm, 50 mm thick: their tops 0.2 m up, 100 mm between them.
fn deck() -> World {
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    world.static_friction = 0.6;
    let fixed = |center: DVec3, half: DVec3| StaticShape::Box {
        center,
        rotation: DQuat::IDENTITY,
        half,
    };
    for z in [-0.4, 0.0, 0.4] {
        let stringer = fixed(DVec3::new(2.5, 0.075, z), DVec3::new(1.5, 0.075, 0.0375));
        world.statics.push(stringer);
    }
    for k in 0..12 {
        let x = 1.075 + 0.25 * f64::from(k);
        let board = fixed(DVec3::new(x, 0.175, 0.0), DVec3::new(0.075, 0.025, 0.5625));
        world.statics.push(board);
    }
    world
}

/// The same deck of bodies lying on the ground: heavy, so the walk does not shift them.
fn deck_of_bodies() -> World {
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    world.static_friction = 0.6;
    let mut lay = |at: DVec3, half: DVec3, mass: f64| {
        let mut b = Body::rigid(Shape::Box { half }, mass, at, DT);
        b.friction = 0.6;
        world.add(b);
    };
    for z in [-0.4, 0.0, 0.4] {
        lay(
            DVec3::new(2.5, 0.0751, z),
            DVec3::new(1.5, 0.075, 0.0375),
            300.0,
        );
    }
    for k in 0..12 {
        let x = 1.075 + 0.25 * f64::from(k);
        lay(
            DVec3::new(x, 0.1752, 0.0),
            DVec3::new(0.075, 0.025, 0.5625),
            80.0,
        );
    }
    for _ in 0..60 {
        world.step();
    }
    world
}

/// The character's feet's height each step (m), walking `walk` from `feet` for `steps`.
fn heights(world: &mut World, feet: DVec3, walk: DVec3, steps: usize) -> Vec<(f64, f64, f64)> {
    let c = world.add(body(feet, DVec3::Y, DT));
    let mut reactions = Vec::new();
    let mut out = Vec::new();
    for k in 0..steps {
        let asked = if k < 30 { DVec3::ZERO } else { walk };
        steer(
            world,
            c,
            Intent::walk(asked, false),
            (DVec3::Y, None),
            0.0,
            &mut reactions,
        );
        world.step();
        release(world, &mut reactions);
        let s = &world.bodies[c].structure;
        out.push((s.position[0].x, s.position[0].y - CENTRE, s.velocity[0].y));
    }
    out
}

/// Walking onto the deck from the ground and over it, between its stringers and over one, at
/// 1.4 m/s: from 1.2 m on the feet stay on the boards' tops within a centimetre, never
/// rising or falling faster than 0.1 m/s; the deck fixed and of bodies. (One ray under the
/// hips: between stringers the body fell through each gap towards the ground below; over a
/// stringer it dropped 5 cm onto it and climbed the next board.)
#[test]
fn a_deck_with_gaps_is_walked_over_level() {
    for (z, bodies) in [(0.2, false), (0.0, false), (0.2, true), (0.0, true)] {
        let mut world = if bodies { deck_of_bodies() } else { deck() };
        // From the ground onto it (its first board's edge at 1 m), past the step up's settling
        // (up by 2.0 m on the deck of bodies, at a person's 0.4 m/s).
        let walked = heights(&mut world, DVec3::new(0.2, 0.0, z), DVec3::X * 1.4, 200);
        let on: Vec<_> = (walked.iter())
            .filter(|(x, _, _)| (2.2..3.6).contains(x))
            .collect();
        assert!(on.len() > 40, "{} steps on the deck", on.len());
        if std::env::var("TRACE").is_ok() {
            for w in &walked {
                eprintln!("{z} {bodies}: x {:.3} feet {:.4} v {:+.3}", w.0, w.1, w.2);
            }
        }
        let low = on.iter().map(|w| w.1).fold(f64::MAX, f64::min);
        let high = on.iter().map(|w| w.1).fold(f64::MIN, f64::max);
        let fastest = on.iter().map(|w| w.2.abs()).fold(0.0, f64::max);
        assert!(
            low > 0.19 && high < 0.21,
            "at {z} (bodies {bodies}): the feet {low:.3}–{high:.3} m"
        );
        assert!(fastest < 0.1, "at {z} (bodies {bodies}): {fastest:.2} m/s");
    }
}

/// Standing still over a gap between stringers for 3 s: the feet stay on the boards beside it.
#[test]
fn standing_over_a_gap_the_feet_span_it() {
    let mut world = deck();
    // Over the gap between the third and fourth boards (1.65–1.75 m), between stringers.
    let stood = heights(&mut world, DVec3::new(1.7, 0.2, 0.2), DVec3::ZERO, 180);
    let low = stood.iter().map(|w| w.1).fold(f64::MAX, f64::min);
    assert!(low > 0.19, "the feet sank to {low:.3} m");
}

/// A sleeper (100 mm high, 150 mm wide, 7.6 kg) lying across the way at 1.4 m/s: the feet step
/// over it, the body neither rising more than 2 cm nor slowing.
#[test]
fn a_sleeper_across_the_way_is_stepped_over() {
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    world.static_friction = 0.6;
    let half = DVec3::new(0.075, 0.05, 0.6);
    let sleeper = Body::rigid(Shape::Box { half }, 7.6, DVec3::new(1.5, 0.0501, 0.0), DT);
    world.add(sleeper);
    let walked = heights(&mut world, DVec3::ZERO, DVec3::X * 1.4, 150);
    let near: Vec<_> = (walked.iter())
        .filter(|(x, _, _)| (1.0..2.0).contains(x))
        .collect();
    let high = near.iter().map(|w| w.1).fold(f64::MIN, f64::max);
    assert!(
        !near.is_empty() && high < 0.02,
        "the feet rose to {high:.3} m"
    );
    let s = &world.bodies[1].structure;
    assert!(
        s.velocity[0].x > 1.35,
        "slowed to {:.2} m/s",
        s.velocity[0].x
    );
}

/// Standing on the ground with a beam (150 mm wide, 200 mm high, heavy) lying along the way
/// under the hips, and walking along it: the feet stand astride it on the ground. (One ray:
/// on it, 0.2 m up.)
#[test]
fn a_beam_lying_along_the_way_is_stood_astride() {
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    world.static_friction = 0.6;
    let half = DVec3::new(2.0, 0.1, 0.075);
    let beam = Body::rigid(Shape::Box { half }, 300.0, DVec3::new(2.0, 0.1001, 0.0), DT);
    world.add(beam);
    let walked = heights(&mut world, DVec3::new(0.5, 0.0, 0.0), DVec3::X * 1.0, 150);
    let high = walked.iter().map(|w| w.1).fold(f64::MIN, f64::max);
    assert!(high < 0.01, "the feet rose to {high:.3} m");
}

/// Walking along a plank (150 mm wide, 50 mm thick) laid half a metre up on two blocks: the feet
/// stay on it (beside it is no ground within a step down).
#[test]
fn along_a_plank_over_a_drop_the_feet_stay_on_it() {
    let mut world = World::new(DT);
    world.statics.push(StaticShape::Plane {
        normal: DVec3::Y,
        offset: 0.0,
    });
    world.static_friction = 0.6;
    for x in [0.3, 3.7] {
        world.statics.push(StaticShape::Box {
            center: DVec3::new(x, 0.25, 0.0),
            rotation: DQuat::IDENTITY,
            half: DVec3::new(0.3, 0.25, 0.5),
        });
    }
    let half = DVec3::new(2.0, 0.025, 0.075);
    let plank = Body::rigid(Shape::Box { half }, 20.0, DVec3::new(2.0, 0.5251, 0.0), DT);
    world.add(plank);
    let walked = heights(&mut world, DVec3::new(0.5, 0.55, 0.0), DVec3::X * 1.0, 150);
    // Clear of the blocks (beside the plank on them is their top, 2.5 cm down: stood astride).
    let low = (walked.iter())
        .filter(|(x, _, _)| (0.9..3.1).contains(x))
        .map(|w| w.1)
        .fold(f64::MAX, f64::min);
    assert!(low > 0.53, "the feet came down to {low:.3} m");
}
