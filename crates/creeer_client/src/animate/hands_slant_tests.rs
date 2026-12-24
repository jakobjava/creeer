//! A handle held slantwise (ADR-0138), on the engineer as exported.

use super::super::tests::{engineer, thumb_laid};
use super::super::{Hands, Hold, MOST};
use super::*;

/// Handles a knife has, both hands: every finger and the thumb on it, none in it, the index
/// finger bent round it as the others are, and what it holds nearer the forearm's line than
/// square across the fist.
#[test]
fn the_fingers_close_on_a_handle_that_lies_slantwise() {
    let hands = Hands::new(&engineer()).expect("fingers");
    let shapes = hands.shapes();
    for (side, hand) in hands.hands.iter().enumerate() {
        for radius in [0.011, 0.0135, 0.016] {
            let held = shapes[side].rest(Hold::Slant(radius));
            let along = held.rotation * DVec3::Y;
            let off = along.angle_between(hand.down).to_degrees();
            assert!((50.0..65.0).contains(&off), "{off} from the hand's line");
            let bends = hand.slanting(radius);
            for (k, digit) in hand.digits.iter().enumerate().skip(1) {
                let p = digit.points(bends.fingers[k - 1], digit.tip());
                let near = [0, 1, 2].map(|j| {
                    distance_to_line(p[j], p[j + 1], held.position, along) - radius - FINGER
                });
                let nearest = near.iter().copied().fold(f64::MAX, f64::min);
                println!(
                    "{side} {radius} finger {k}: {:.1?} mm off",
                    near.map(|d| d * 1e3)
                );
                assert!(nearest > -1e-3, "finger {k} in the handle: {near:?}");
                // (The little finger is bent as far as it goes, up to 2 mm short of it.)
                let ends = (1..3).all(|j| bends.fingers[k - 1][j] > 0.99 * MOST[j]);
                assert!(nearest < 1e-3 || ends, "finger {k} off it: {near:?}");
                let bent: f64 = bends.fingers[k - 1].iter().sum();
                assert!(bent > 2.0, "finger {k} points out: bent {bent}");
            }
            let thumb = thumb_laid(hand, &bends);
            for j in 1..3 {
                let d = distance_to_line(thumb[j], thumb[j + 1], held.position, along);
                assert!(d > radius + FINGER - 3e-3, "the thumb in it: {d}");
            }
        }
    }
}
