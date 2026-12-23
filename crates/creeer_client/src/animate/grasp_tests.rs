//! Choosing a hold (`grasp_choose.rs`) on true shapes (`grasp_shape.rs`; ADR-0128). What the
//! chosen holds look like on the body is `arms_tests.rs`'.

use super::super::arms::tests::{bar, engineer, load};
use super::*;
use creeer_math::glam::DQuat;
use creeer_sim::character;

#[test]
fn a_shapes_surface_is_where_it_is() {
    let half = DVec3::new(0.2, 0.05, 0.1);
    let shape = Shape::of(&load(half, Vec::new(), DVec3::ZERO, DQuat::IDENTITY, true));
    assert!((shape.apart(DVec3::Y * 0.08) - 0.03).abs() < 1e-12);
    assert!((shape.apart(DVec3::ZERO) + 0.05).abs() < 1e-12);
    assert!((shape.support(DVec3::X) - 0.2).abs() < 1e-12);
    let p = shape.nearest(DVec3::new(0.1, 0.3, 0.0), None);
    assert!((p - DVec3::new(0.1, 0.05, 0.0)).length() < 1e-6, "{p}");
    // A bar's corners: its hull, not its box.
    let shape = Shape::of(&load(
        half,
        bar(0.5, 0.02),
        DVec3::ZERO,
        DQuat::IDENTITY,
        true,
    ));
    let corner = shape.apart(DVec3::new(0.0, 0.02, 0.02));
    assert!(corner > 0.005, "{corner} m off a round bar's side");
}

/// The hold is the same each time it is chosen, on the surface, and soon found: it is chosen in
/// the frame the thing is taken in.
#[test]
fn a_hold_is_chosen_on_the_surface_the_same_and_soon() {
    let hands = engineer();
    let shapes = hands.shapes();
    let feet = DVec3::ZERO;
    let centre = DVec3::Y * character::heights().0;
    for (name, half, points, one) in [
        (
            "stick",
            DVec3::new(0.4, 0.015, 0.015),
            bar(0.4, 0.015),
            true,
        ),
        ("block", DVec3::new(0.14, 0.1, 0.12), Vec::new(), false),
        ("pole", DVec3::new(1.0, 0.03, 0.03), bar(1.0, 0.03), false),
    ] {
        let thing = load(half, points, DVec3::ZERO, DQuat::IDENTITY, one);
        let frame = thing.borne(centre, DVec3::Y, DVec3::Z);
        let shape = Shape::of(&thing);
        let body = Reaching {
            torso: Frame64::from_position(feet),
            up: DVec3::Y,
            forward: DVec3::Z,
        };
        let choose = || thing.choose(frame, &shape, &body, (&shapes, Some(&hands)), false);
        let first = choose();
        let mut soonest = f64::MAX;
        for _ in 0..5 {
            let start = std::time::Instant::now();
            assert_eq!(choose(), first, "{name}");
            soonest = soonest.min(start.elapsed().as_secs_f64() * 1e3);
        }
        println!("{name}: chosen in {soonest:.2} ms");
        assert!(soonest < 8.0, "{name}: {soonest} ms");
        assert_eq!(first[1].is_none(), one, "{name}: hands");
        for reach in first.into_iter().flatten() {
            let off = shape.apart(reach.frame.position);
            // (Round an edge its hollow bridges the corner; how the skin lies: `arms_tests.rs`.)
            assert!(off.abs() < 0.02, "{name}: the palm {off} m off it");
        }
    }
}
