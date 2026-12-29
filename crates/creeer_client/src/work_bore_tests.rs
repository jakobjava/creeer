//! The mouse's circles are the crank's (ADR-0157).

use super::*;

const DT: f64 = 1.0 / 60.0;

fn bore() -> Bore {
    Bore {
        bit: Bit {
            radius: 0.0125,
            pitch: 0.004,
            lead: 0.008,
            back: 0.45,
            throw: 0.11,
        },
        angle: 0.5 * PI,
        meant: 0.5 * PI,
        way: (0.0, 0.0),
        taken: None,
        fed: 0.0,
        most: 0.0,
        told: false,
        through: None,
        gone: 0.0,
        pulled: (0.0, 0.0),
        out: false,
        to: DVec3::ZERO,
    }
}

/// The turns the crank makes while the mouse goes along `path` (pixels to the right and up at a time).
fn turns(path: impl Fn(f64) -> (f64, f64), seconds: f64) -> f64 {
    let (mut b, mut at) = (bore(), path(0.0));
    let from = b.angle;
    let mut t = 0.0;
    while t < seconds {
        t += DT;
        let to = path(t);
        // (Whole pixels, as a mouse tells.)
        let by = ((to.0 - at.0).round(), (to.1 - at.1).round());
        at = (at.0 + by.0, at.1 + by.1);
        b.turned(by);
        b.turns(DT, Some(1.0));
    }
    (b.angle - from) / TAU
}

fn round(t: f64, turns: f64, (wide, high): (f64, f64)) -> (f64, f64) {
    let (sin, cos) = det::sin_cos(TAU * turns * t);
    (wide * sin, high * cos)
}

#[test]
fn a_circle_of_the_mouse_is_a_turn_whatever_its_size() {
    for size in [70.0, 120.0, 250.0, 500.0] {
        let went = turns(|t| round(t, 1.0, (size, size)), 5.0);
        assert!((went - 5.0).abs() < 0.6, "{size} pixels: {went} turns");
    }
}

#[test]
fn a_lopsided_wobbling_circle_is_a_turn_as_well() {
    for (wide, high) in [(200.0, 70.0), (60.0, 180.0)] {
        let path = |t: f64| {
            let (x, y) = round(t, 1.0, (wide, high));
            let shakes = 6.0 * det::sin(47.0 * t);
            (x + shakes + 30.0 * det::sin(2.3 * t), y - 0.5 * shakes)
        };
        let went = turns(path, 6.0);
        assert!((went - 6.0).abs() < 0.8, "{wide} by {high}: {went} turns");
    }
}

/// Round the other way it goes back; up and down it still goes round; held still it stands.
#[test]
fn it_goes_the_way_the_hand_does() {
    let back = turns(|t| round(-t, 1.0, (150.0, 150.0)), 5.0);
    assert!((-5.6..-4.0).contains(&back), "{back} turns");
    let up_and_down = turns(|t| (0.0, 150.0 * det::sin(TAU * t)), 5.0);
    assert!(up_and_down > 3.0, "{up_and_down} turns");
    assert!(turns(|_| (0.0, 0.0), 2.0).abs() < 1e-9);
    // One way on and on it gets no farther than where the hand goes that way.
    assert!(turns(|t| (900.0 * t, 0.0), 3.0).abs() < 1.0);
}

/// It is no farther in than its hole lets it, and stands then.
#[test]
fn the_crank_stands_where_the_wood_does_not_give() {
    let mut b = bore();
    for k in 0..600 {
        let (x, y) = round(f64::from(k) * DT, 1.0, (150.0, 150.0));
        let (u, v) = round(f64::from(k + 1) * DT, 1.0, (150.0, 150.0));
        b.turned((u - x, v - y));
        b.turns(DT, Some(0.0));
    }
    // (The hand circles back toward it as well, and takes it a hair back.)
    let short = b.bit.lead + BEHIND - b.fed;
    assert!((-1e-9..2e-4).contains(&short), "{short} m short");
}

/// Wherever the crank stands and wherever the hand begins its circle, it goes on from there.
#[test]
fn taken_up_anywhere_it_goes_forward_at_once() {
    for from in 0..8 {
        for start in 0..8 {
            let mut b = bore();
            (b.angle, b.meant) = (f64::from(from) * TAU / 8.0, f64::from(from) * TAU / 8.0);
            let (was, mut least) = (b.angle, b.angle);
            let at = |k: i32| {
                round(
                    f64::from(k) * DT + f64::from(start) / 8.0,
                    1.0,
                    (120.0, 120.0),
                )
            };
            for k in 0..180 {
                let ((x, y), (u, v)) = (at(k), at(k + 1));
                b.turned((u - x, v - y));
                b.turns(DT, Some(1.0));
                least = least.min(b.angle);
            }
            assert!(
                was - least < 0.05,
                "{from}/{start}: back by {}",
                was - least
            );
            let went = (b.angle - was) / TAU;
            assert!((went - 3.0).abs() < 0.7, "{from}/{start}: {went} turns");
        }
    }
}
