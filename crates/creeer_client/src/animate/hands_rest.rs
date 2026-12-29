//! Where each hand touches what it holds, in the model at rest (G2.10, ADR-0036): the frame its
//! arm is placed by (`arms.rs`): a handle's axis amid the fingers (`Hold::Grip`, as
//! `Hands::grip`), or the palm's skin at the fingers' roots, which lies on the surface held
//! (`Hold::Fitted`, `Hold::Open`; ADR-0128).

use super::pinch::Pinched;
use super::{FINGER, Hands, Hold};
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::character::bones;

/// How far the palm's skin in its glove lies out from the line of the knuckles and the wrist (m).
const PALM_SKIN: f64 = 0.018;

/// A hand's shape at rest (the model's frame): its wrist and knuckles, its palm's normal (out
/// of it), the way across it past the index finger, and down it towards the fingertips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandShape {
    pub wrist: DVec3,
    pub knuckles: DVec3,
    pub palm: DVec3,
    pub across: DVec3,
    pub down: DVec3,
    /// Where it has a handle held as a pencil is.
    pub pinched: Pinched,
}

impl HandShape {
    /// The ragdoll's hand `side` (0 the right) without the model's fingers, from its segment:
    /// the knuckles at its middle, down it from the wrist, the palm to the body's middle (the
    /// animation's own tests; the game's are the model's, `Hands::shapes`).
    pub fn approximate(side: usize) -> Self {
        let wrist = bones::joints()[super::super::skeleton::ELBOW[side] + 1].2;
        let knuckles = bones::centres()[[5, 11][side]];
        let down = (knuckles - wrist).normalize();
        let across = DVec3::Z.reject_from(down).normalize();
        let palm = across.cross(down) * if side == 0 { 1.0 } else { -1.0 };
        let index = knuckles + across * 0.03;
        let pinched = Pinched {
            knuckle: index + across * FINGER,
            beside: across,
            pad: index + down * 0.035 + palm * 0.055,
            faces: (palm - down).normalize(),
        };
        Self {
            pinched,
            wrist,
            knuckles,
            palm,
            across,
            down,
        }
    }

    /// The frame `hold` holds by, at rest: its origin where it touches (a handle's axis amid
    /// the fingers; the palm's skin at the fingers' roots), its +y across the palm past the index
    /// finger, its +z down the hand (`Hands::grip`'s).
    pub fn rest(&self, hold: Hold) -> Frame64 {
        if let Hold::Pinch(radius) = hold {
            return self.pinched.frame(radius, self.down);
        }
        if let Hold::Slant(radius) = hold {
            return self.slanted(radius);
        }
        let y = self.across;
        let z = self.down.reject_from(y).normalize();
        let x = y.cross(z);
        let at = match hold {
            Hold::Grip(radius) => {
                self.knuckles - self.down * radius + self.palm * (radius + FINGER)
            }
            Hold::Pinch(_) | Hold::Slant(_) | Hold::Fitted(_) | Hold::Open | Hold::Relaxed => {
                self.knuckles + self.palm * PALM_SKIN
            }
        };
        Frame64::new(at, DQuat::from_mat3(&DMat3::from_cols(x, y, z)))
    }

    /// The hold's frame of an open hand lying flat at `at` on a surface of `normal`, its fingers
    /// pointing `fingers` way.
    pub fn flat_on(&self, at: DVec3, normal: DVec3, fingers: DVec3) -> Frame64 {
        let z = (fingers.reject_from(normal)).normalize_or(normal.any_orthonormal_vector());
        let x = normal * -self.palm_sign();
        Frame64::new(at, DQuat::from_mat3(&DMat3::from_cols(x, z.cross(x), z)))
    }

    /// Which way the palm faces along the hold's frame's x: +1 or −1 (the left hand is the
    /// right's mirror).
    pub fn palm_sign(&self) -> f64 {
        let y = self.across;
        let z = self.down.reject_from(y).normalize();
        self.palm.dot(y.cross(z)).signum()
    }
}

impl Hands {
    /// Both hands' shapes at rest (right, left).
    pub fn shapes(&self) -> [HandShape; 2] {
        self.hands.each_ref().map(|h| HandShape {
            wrist: h.wrist,
            knuckles: h.knuckles,
            palm: h.palm,
            across: h.across,
            down: h.down,
            pinched: h.pinched(),
        })
    }
}
