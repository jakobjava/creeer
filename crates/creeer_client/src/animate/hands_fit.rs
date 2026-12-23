//! Fingers closed on the true surface of what they hold (ADR-0128, decision 4), as grasp
//! planners such as GraspIt close them: each digit bends from the hand out until a bone meets
//! the surface; that joint and those before it stop there, and the ones beyond go on.

use super::{Bends, FINGER, Hand, Hands, MOST, RELAXED};
use creeer_math::glam::DVec3;

/// The steps a digit closes in on a surface.
const STEPS: u32 = 90;
/// How far a finger bends back at its knuckle, opened round something (rad: 34°, of the 45° it
/// can), and the steps it is tried in.
const BENT_BACK: f64 = 0.6;
const BACK_STEPS: u32 = 12;
/// The places along a bone that are held against the surface.
const ALONG: [f64; 3] = [0.35, 0.7, 1.0];

impl Hands {
    /// Hand `side`'s bends closed on a surface: `apart` how far a point of the hand at rest (the
    /// model's frame) is from it (m, negative inside).
    pub fn fit(&self, side: usize, apart: &dyn Fn(DVec3) -> f64) -> Bends {
        let hand = &self.hands[side];
        let near = |a: DVec3, b: DVec3| {
            ALONG
                .map(|t| apart(a.lerp(b, t)))
                .into_iter()
                .fold(f64::MAX, f64::min)
        };
        let fingers = [1, 2, 3, 4].map(|k| hand.around(k, &|p, i| near(p[i], p[i + 1]) <= FINGER));
        Bends::new(fingers, hand.thumb_on(apart, &hand.laid(&fingers)))
    }
}

#[cfg(test)]
impl Hands {
    /// Hand `side`'s digits' joints and tips at rest (the model's frame).
    pub fn heads(&self, side: usize) -> [[DVec3; 4]; 5] {
        std::array::from_fn(|k| {
            let d = &self.hands[side].digits[k];
            let last = (d.heads[2] - d.heads[1]).normalize();
            [
                d.heads[0],
                d.heads[1],
                d.heads[2],
                d.heads[2] + last * d.tip(),
            ]
        })
    }
}

impl Hand {
    /// Finger `k` closed until its bones meet (`meets`) what they close on; one that meets
    /// nothing is left as a hand at ease leaves it.
    fn around(&self, k: usize, meets: &dyn Fn(&[DVec3; 4], usize) -> bool) -> [f64; 3] {
        let digit = &self.digits[k];
        let tip = digit.tip();
        // Open, some of it would be in the thing already (a hand at rest is a little curled, and
        // the thing not square to the palm): bent back at the knuckle until it is not.
        let mut bends = [0.0; 3];
        for step in 0..=BACK_STEPS {
            bends[0] = -BENT_BACK * f64::from(step) / f64::from(BACK_STEPS);
            let p = digit.points(bends, tip);
            if !(0..3).any(|i| meets(&p, i)) {
                break;
            }
        }
        let open = bends[0];
        let mut moving = 0;
        for step in 1..=STEPS {
            if moving == 3 {
                break;
            }
            let s = f64::from(step) / f64::from(STEPS);
            let mut next = bends;
            for j in moving..3 {
                let from = if j == 0 { open } else { 0.0 };
                next[j] = from + (MOST[j] - from) * s;
            }
            let p = digit.points(next, tip);
            match (moving..3).find(|&i| meets(&p, i)) {
                Some(i) => moving = i + 1,
                None => bends = next,
            }
        }
        if moving == 0 {
            RELAXED[k].map(f64::to_radians)
        } else {
            bends
        }
    }
}
