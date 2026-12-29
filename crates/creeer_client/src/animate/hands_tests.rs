//! The fingers against their measures (G1.4b), on the engineer as exported.

use super::*;
use creeer_art::Palette;
use creeer_art::model::Model;
use creeer_art::model_skin::Bone;
use creeer_sim::character::bones::{self, SEGMENT_NAMES};

/// The engineer's bones, as the game loads them.
pub(super) fn engineer() -> Vec<Bone> {
    let data = crate::content::data();
    let palette = Palette::from_data(&data).expect("palette");
    let bytes = data.binary("models/engineer.glb").expect("the engineer");
    Model::read(bytes, &palette).expect("model").bones
}

/// The segments at rest (the model's own frame).
fn at_rest() -> Vec<Frame64> {
    vec![Frame64::IDENTITY; SEGMENT_NAMES.len()]
}

#[test]
fn the_engineer_has_three_bones_a_digit_in_each_hand() {
    let bones = engineer();
    for name in bones::finger_bones() {
        assert!(bones.iter().any(|b| b.name == name), "no bone {name}");
    }
    assert!(bones::skeleton_problems(&bones).is_empty());
    assert!(Hands::new(&bones).is_some());
}

#[test]
fn relaxed_the_joints_bend_as_measured_towards_the_palm_the_fingers_together() {
    let hands = Hands::new(&engineer()).expect("fingers");
    let frames = hands.pose(&at_rest(), [Hold::Relaxed; 2]);
    for (side, hand) in hands.hands.iter().enumerate() {
        for (k, digit) in hand.digits.iter().enumerate() {
            let f = &frames[side * 15 + k * 3..side * 15 + k * 3 + 3];
            // The middle and last joints: each bone turned from the one before by the measure.
            for j in 1..3 {
                let bend = f[j - 1].rotation.angle_between(f[j].rotation).to_degrees();
                assert!((bend - RELAXED[k][j]).abs() < 1e-6, "{k}.{j}: {bend}°");
            }
            // The tip moved towards the palm (the thumb across it).
            if k > 0 {
                let straight = digit.points([0.0; 3], 0.02)[3];
                let bent = digit.points(RELAXED[k].map(f64::to_radians), 0.02)[3];
                assert!(
                    (bent - straight).dot(hand.palm) > 0.0,
                    "digit {k} bends back"
                );
            }
        }
        let [straight, bent] = [Bends::OPEN, Bends::relaxed()].map(|b| {
            let [one, two, three] =
                hand.digits[0].turned(Frame64::IDENTITY, hand.thumb.turns(b.base, b.thumb));
            let _ = (one, two);
            three.transform_point(hand.digits[0].heads[2] * 2.0 - hand.digits[0].heads[1])
        });
        assert!(
            (bent - straight).dot(hand.across) < -0.01,
            "the thumb bends away"
        );
        // The fingers' first bones lie beside the middle finger's, in the palm's plane.
        let flat = |d: DVec3| (d - hand.palm * d.dot(hand.palm)).normalize();
        let dir = |k: usize| {
            let p = hand.digits[k].points([0.0; 3], 0.0);
            flat(p[1] - p[0])
        };
        for k in [1, 3, 4] {
            let apart = dir(k).angle_between(dir(2)).to_degrees();
            assert!(apart < 0.5, "finger {k} {apart}° from the middle finger");
        }
    }
}

#[test]
fn gripping_the_fingers_close_on_the_handle() {
    let hands = Hands::new(&engineer()).expect("fingers");
    // A handle of 35 mm, the middle of the most comfortable (30–40 mm, n = 24).
    let radius = 0.0175;
    for hand in &hands.hands {
        let centre = hand.handle(radius);
        for (k, (digit, measured)) in hand.digits.iter().zip(RELAXED).enumerate().skip(1) {
            let bends = hand.wrapped(k, radius);
            let p = digit.points(bends, digit.tip());
            // Each bone meets the handle, none passes into it.
            for j in 0..3 {
                let d = distance_to_line(p[j], p[j + 1], centre, hand.across);
                assert!(d > radius + FINGER - 1e-3, "{k}.{j} in the handle by {d}");
                assert!(bends[j] < MOST[j] + 1e-9);
            }
            // Closed further than relaxed.
            let total: f64 = bends.iter().sum();
            let relaxed: f64 = measured.iter().map(|b| b.to_radians()).sum();
            assert!(
                total > relaxed,
                "finger {k}: {total} rad, relaxed {relaxed}"
            );
        }
    }
}

/// The fingers' share of the animation's budget (G1.3g: 0.05 ms of CPU a character a frame):
/// both hands posed, one relaxed and one gripping (its closing worked out once).
#[test]
fn the_fingers_are_posed_within_the_budget() {
    let hands = Hands::new(&engineer()).expect("fingers");
    let segments = at_rest();
    let hold = [Hold::Grip(0.0175), Hold::Relaxed];
    hands.pose(&segments, hold);
    let frames = 6000u32;
    let start = std::time::Instant::now();
    for _ in 0..frames {
        std::hint::black_box(hands.pose(&segments, hold));
    }
    let each = start.elapsed().as_secs_f64() * 1e3 / f64::from(frames);
    println!("both hands posed in {each:.4} ms");
    // Debug builds run slower; in release it is far within.
    assert!(each < 0.02, "{each} ms");
}

#[test]
fn open_the_fingers_lie_straight_and_together() {
    let hands = Hands::new(&engineer()).expect("fingers");
    let frames = hands.pose(&at_rest(), [Hold::Open; 2]);
    for side in 0..2 {
        for k in 0..5 {
            let f = &frames[side * 15 + k * 3..side * 15 + k * 3 + 3];
            // Each bone in line with the one before it; the thumb as modelled.
            for j in 1..3 {
                assert!(f[j - 1].rotation.angle_between(f[j].rotation) < 1e-9);
            }
            if k == 0 {
                assert!(f[0].rotation.angle_between(DQuat::IDENTITY) < 1e-9);
            }
        }
    }
}

#[test]
fn a_held_tool_lies_along_the_handle_the_fingers_close_on() {
    let hands = Hands::new(&engineer()).expect("fingers");
    let radius = 0.016;
    let grip = hands.grip(0, radius);
    let hand = &hands.hands[0];
    // Its origin on the handle's axis, its handle (+y) across the palm out past the index.
    assert!((grip.position - hand.handle(radius)).length() < 1e-12);
    assert!((grip.rotation * DVec3::Y).dot(hand.across) > 1.0 - 1e-9);
    // Its working end (+z) towards the fingertips, square to the handle.
    let ahead = grip.rotation * DVec3::Z;
    assert!(ahead.dot(hand.down) > 0.5 && ahead.dot(hand.across).abs() < 1e-9);
    // The gripping fingers wrap it: each finger's first and last bones bear on it, and its tip
    // lies round the handle's far side from the palm.
    for k in 1..5 {
        let digit = &hand.digits[k];
        let p = digit.points(hand.wrapped(k, radius), digit.tip());
        for j in [0, 2] {
            let d = distance_to_line(p[j], p[j + 1], grip.position, hand.across);
            assert!(
                d < radius + FINGER + 1e-3,
                "{k}.{j}: {d} m from the handle's axis"
            );
        }
        let round = (p[3] - grip.position).dot(hand.palm);
        assert!(
            round > 0.0,
            "finger {k}'s tip {round} m short of the handle's far side"
        );
    }
}

/// Each hand's shape at rest gives the frames its arm is placed by (G2.10): gripping, the
/// tool's (`Hands::grip`).
#[test]
fn a_hand_at_rest_gives_the_frame_a_tool_is_gripped_by() {
    let hands = Hands::new(&engineer()).expect("fingers");
    let shapes = hands.shapes();
    for (side, hand) in hands.hands.iter().enumerate() {
        let grip = hands.grip(side, 0.02);
        let rest = shapes[side].rest(Hold::Grip(0.02));
        assert!((rest.position - grip.position).length() < 1e-12);
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            assert!((rest.rotation * axis - grip.rotation * axis).length() < 1e-12);
        }
        // The palm faces along the hold's x as `palm_sign` says.
        let x = rest.rotation * DVec3::X;
        assert!((x.dot(hand.palm) - shapes[side].palm_sign()).abs() < 1e-9);
    }
}

/// How the thumb of `hand` lies closed on something (its bends, how far a point is from it):
/// its joints and tip.
pub(super) fn thumb_laid(hand: &Hand, bends: &Bends) -> [DVec3; 4] {
    let f = (hand.digits[0]).turned(Frame64::IDENTITY, hand.thumb.turns(bends.base, bends.thumb));
    let h = hand.digits[0].heads;
    let tip = h[2] + (h[2] - h[1]).normalize() * hand.digits[0].tip();
    [
        f[0].transform_point(h[0]),
        f[1].transform_point(h[1]),
        f[2].transform_point(h[2]),
        f[2].transform_point(tip),
    ]
}

/// On a handle, a stick, stones of three sizes and a broad side, both hands: the thumb within a
/// thumb's joints, its bones in nothing, its pad on the thing or on the fingers closed on it, and
/// on the far side of it from the palm (a fist, not a thumb laid along the stick: the user,
/// 2026-12-22, "the thumb looks broken").
#[test]
fn the_thumb_closes_over_what_is_held() {
    let hands = Hands::new(&engineer()).expect("fingers");
    let shapes = hands.shapes();
    for (side, hand) in hands.hands.iter().enumerate() {
        let palm = shapes[side].rest(Hold::Open).position;
        let bar = |r: f64| {
            let (c, y) = (palm + hand.palm * r - hand.down * 0.01, hand.across);
            move |p: DVec3| (p - c).reject_from(y).length() - r
        };
        let ball = |r: f64| {
            let c = palm + hand.palm * r - hand.down * 0.01;
            move |p: DVec3| (p - c).length() - r
        };
        let flat = |p: DVec3| -(p - palm).dot(hand.palm);
        type Apart<'a> = Box<dyn Fn(DVec3) -> f64 + 'a>;
        let things: [(&str, bool, Apart<'_>); 7] = [
            ("stick 24 mm", true, Box::new(bar(0.012))),
            ("stick 36 mm", true, Box::new(bar(0.018))),
            ("stick 48 mm", true, Box::new(bar(0.024))),
            ("stone 5 cm", false, Box::new(ball(0.025))),
            ("stone 9 cm", false, Box::new(ball(0.045))),
            ("stone 14 cm", false, Box::new(ball(0.07))),
            ("a broad side", false, Box::new(flat)),
        ];
        for (name, over, apart) in &things {
            let start = std::time::Instant::now();
            let bends = hands.fit(side, apart);
            let took = start.elapsed().as_secs_f64() * 1e3;
            let p = thumb_laid(hand, &bends);
            let fingers = hand.laid(&bends.fingers);
            let deep = (1..3)
                .flat_map(|i| [0.4, 0.7, 1.0].map(|t| FINGER - apart(p[i].lerp(p[i + 1], t))))
                .fold(0.0, f64::max);
            let on_fingers = (fingers.iter())
                .flat_map(|f| [0, 1, 2].map(|j| segment_distance(p[2], p[3], f[j], f[j + 1])))
                .fold(f64::MAX, f64::min)
                - 2.0 * FINGER;
            let pad = p[2].lerp(p[3], 0.7);
            let off = (apart(pad) - FINGER).min(on_fingers);
            println!(
                "{side} {name}: base {:.0?}, joints {:.0?} deg, {:.1} mm in, pad {:.1} mm off, fingers {:.1}, {took:.2} ms",
                bends.base.map(f64::to_degrees),
                bends.thumb.map(f64::to_degrees),
                deep * 1e3,
                off * 1e3,
                on_fingers * 1e3
            );
            assert!(deep < 3e-3, "{side} {name}: {deep} m in it");
            assert!(on_fingers > -3e-3, "{side} {name}: through the fingers");
            assert!(off < 8e-3, "{side} {name}: its pad {off} m off");
            for (bend, most) in bends.thumb.into_iter().zip(thumb::MOST) {
                assert!((0.0..=most + 1e-9).contains(&bend), "{name}: {bend}");
            }
            if *over {
                let out = (pad - palm).dot(hand.palm);
                assert!(out > 0.02, "{side} {name}: beside it, {out} m out");
            }
        }
    }
}
