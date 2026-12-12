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

/// A squared stringer (150×75 mm, 3 m) across the body at carrying distance, held at its
/// balance point: both hands under its bottom face (75 mm below its axis, not on the axis as
/// a round pole), palms up into that face.
#[test]
fn hands_lie_on_a_squared_beams_bottom_face() {
    let centre = DVec3::new(0.0, 1.3, 0.38);
    let mut load = at(centre, DVec3::new(1.5, 0.075, 0.0375), Vec::new(), None);
    load.one_hand = false;
    let hands = hands();
    let reaches = load.reaches(&reaching(), &hands, &|_| true);
    for (s, reach) in reaches.iter().enumerate() {
        let reach = reach.expect("both hands");
        assert_eq!(reach.hold, Hold::Edge, "hand {s}");
        let p = reach.frame.position;
        assert!(
            (p.y - (centre.y - 0.075)).abs() < 0.01,
            "hand {s} at {p}, bottom face at {}",
            centre.y - 0.075
        );
        let palm = reach.frame.rotation * DVec3::X * hands[s].palm_sign();
        assert!(palm.dot(DVec3::Y) > 0.96, "hand {s} palm {palm}, not up");
    }
}

/// The drawn hands on a 3 m beam spread as the server's torque law assumes
/// (`carry::hands_span(3.0)` = 1.1 m), not the old 0.4 m shoulder-width grip.
#[test]
fn two_hands_on_a_long_beam_span_what_the_torque_law_assumes() {
    let mut load = at(
        DVec3::new(0.0, 1.3, 0.38),
        DVec3::new(1.5, 0.075, 0.0375),
        Vec::new(),
        None,
    );
    load.one_hand = false;
    let reaches = load.reaches(&reaching(), &hands(), &|_| true);
    let apart = (reaches[0].expect("right").frame.position
        - reaches[1].expect("left").frame.position)
        .length();
    let want = creeer_sim::carry::hands_span(3.0);
    assert!((apart - want).abs() < 0.01, "{apart} m apart, want {want}");
}

/// A vertical squared load: the thumb way is along its axis, the other hand axes are
/// body-relative and mirrored (no arbitrary orthonormal fallback when the shoulder→grip
/// ray runs along the axis), and the hands lie on its body-facing face.
#[test]
fn a_vertical_loads_hands_have_a_body_relative_frame() {
    let centre = DVec3::new(0.0, 1.45, 0.45);
    let mut load = at(centre, DVec3::new(0.0375, 1.5, 0.075), Vec::new(), None);
    load.one_hand = false;
    let reaches = load.reaches(&reaching(), &hands(), &|_| true);
    let mut zs = [DVec3::ZERO; 2];
    for (s, reach) in reaches.iter().enumerate() {
        let reach = reach.expect("both hands");
        let (y, z) = (
            reach.frame.rotation * DVec3::Y,
            reach.frame.rotation * DVec3::Z,
        );
        zs[s] = z;
        assert!(
            y.dot(DVec3::Y).abs() > 0.99,
            "hand {s} y {y} not along the axis"
        );
        assert!(z.dot(DVec3::Y).abs() < 0.1, "hand {s} z {z} not horizontal");
        assert!(
            reach.frame.position.is_finite(),
            "hand {s} {:?}",
            reach.frame
        );
        assert!(
            (reach.frame.position.z - (centre.z - 0.075)).abs() < 0.01,
            "hand {s} at {}, not on the body-facing face",
            reach.frame.position
        );
    }
    assert!(zs[0].dot(zs[1]) < -0.9, "hands not mirrored: {zs:?}");
}

/// A one-hand squared stick with an unequal section (120×40 mm): the palm lies on its
/// lowest face at that face's half-extent, not floating off the narrow face on a round
/// model of its largest half-extent.
#[test]
fn a_one_hand_squared_stick_is_gripped_on_its_lowest_face() {
    let centre = DVec3::new(0.0, 1.3, 0.38);
    let load = at(centre, DVec3::new(0.45, 0.06, 0.02), Vec::new(), None);
    assert!(load.one_hand);
    let hands = hands();
    let [reach, other] = load.reaches(&reaching(), &hands, &|_| true);
    assert!(other.is_none(), "one hand");
    let reach = reach.expect("the right hand");
    assert_eq!(reach.hold, Hold::Edge);
    let p = reach.frame.position;
    assert!(
        (p.y - (centre.y - 0.06)).abs() < 0.01 && (p.z - centre.z).abs() < 0.02,
        "hand at {p}, lowest face y {}",
        centre.y - 0.06
    );
    let palm = reach.frame.rotation * DVec3::X * hands[0].palm_sign();
    assert!(palm.dot(DVec3::Y) > 0.96, "palm {palm}, not up");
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
