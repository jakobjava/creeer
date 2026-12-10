use super::*;
use crate::animate::hands::HandShape;
use creeer_math::Frame64;

/// A load at `centre` in the world, held at its middle.
fn at(centre: DVec3, half: DVec3, points: Vec<DVec3>, ball: Option<f64>) -> Load {
    Load {
        id: 1,
        frame: Frame64::new(centre, DQuat::IDENTITY),
        centre: DVec3::ZERO,
        half,
        grip: DVec3::ZERO,
        one_hand: true,
        points: points.into(),
        ball,
    }
}

fn reaching() -> Reaching {
    Reaching {
        from: [DVec3::new(-0.2, 1.45, 0.0), DVec3::new(0.2, 1.45, 0.0)],
        up: DVec3::Y,
        forward: DVec3::Z,
    }
}

fn hands() -> [HandShape; 2] {
    [HandShape::approximate(0), HandShape::approximate(1)]
}

#[test]
fn a_hand_on_a_ball_lies_on_its_surface_not_its_box_corner() {
    let centre = DVec3::new(0.0, 1.0, 0.0);
    let load = at(centre, DVec3::splat(0.09), Vec::new(), Some(0.09));
    let [reach, _] = load.reaches(&reaching(), &hands(), &|_| true);
    let reach = reach.expect("a hand");
    assert_eq!(reach.hold, Hold::Edge);
    // On the sphere (the box corner would stand √2·r off: 3.7 cm of air).
    let d = (reach.frame.position - centre).length();
    assert!((d - 0.09).abs() < 1e-9, "hand {d} m from the centre");
}

#[test]
fn a_hand_on_a_rock_lies_on_a_corner_of_the_rock() {
    let centre = DVec3::new(0.0, 1.0, 0.0);
    let points = vec![
        DVec3::new(-0.11, 0.0, 0.0),
        DVec3::new(0.11, 0.0, 0.0),
        DVec3::new(0.0, -0.07, 0.0),
        DVec3::new(0.0, 0.07, 0.0),
        DVec3::new(0.0, 0.0, -0.08),
        DVec3::new(0.0, 0.0, 0.08),
    ];
    let load = at(centre, DVec3::new(0.11, 0.07, 0.08), points.clone(), None);
    let [reach, _] = load.reaches(&reaching(), &hands(), &|_| true);
    let reach = reach.expect("a hand");
    assert_eq!(reach.hold, Hold::Edge);
    // At the rock's side corner (the box's side-bottom edge is off the rock).
    let want = centre + DVec3::new(-0.11, 0.0, 0.0);
    assert!(
        (reach.frame.position - want).length() < 1e-9,
        "{}",
        reach.frame.position
    );
    assert!(
        points
            .iter()
            .any(|p| (*p - (reach.frame.position - centre)).length() < 1e-12)
    );
}

#[test]
fn a_tapered_stick_is_held_thin_at_its_thin_end() {
    let ring = |x: f64, r: f64| {
        vec![
            DVec3::new(x, r, 0.0),
            DVec3::new(x, -r, 0.0),
            DVec3::new(x, 0.0, r),
            DVec3::new(x, 0.0, -r),
        ]
    };
    let mut points = ring(-0.5, 0.01);
    points.extend(ring(0.5, 0.03));
    let load = at(DVec3::ZERO, DVec3::new(0.5, 0.03, 0.03), points, None);
    let rings = load.rings(0);
    assert!((load.radius_at(0, 0.03, -0.5, rings) - 0.01).abs() < 1e-12);
    assert!((load.radius_at(0, 0.03, 0.0, rings) - 0.02).abs() < 1e-12);
    assert!((load.radius_at(0, 0.03, 0.5, rings) - 0.03).abs() < 1e-12);
    // A ball's radius, and no points (a box): the fallback.
    let ball = at(DVec3::ZERO, DVec3::splat(0.09), Vec::new(), Some(0.09));
    assert!((ball.radius_at(0, 0.09, 0.0, ball.rings(0)) - 0.09).abs() < 1e-12);
    let plain = at(DVec3::ZERO, DVec3::splat(0.09), Vec::new(), None);
    assert!((plain.radius_at(0, 0.05, 0.0, plain.rings(0)) - 0.05).abs() < 1e-12);
}
