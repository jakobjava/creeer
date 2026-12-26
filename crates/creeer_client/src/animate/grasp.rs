//! Where the hands hold a load (ADR-0128, decision 2), from what the server tells of it (the
//! point held, one hand or two: `creeer_net::entity::Carried`) and its true shape.
//!
//! The hold is **chosen for the hand**: ways to lay a palm on the surface (`grasp_choose.rs`)
//! are each tried with the arm that would have to reach it (`arms.rs`), and the one the arm
//! holds with the least strain is taken, the fingers closed on the surface (`hands_fit.rs`).
//! It is then kept, fixed in the load's frame, until the arm cannot hold it so any more. There
//! is no list of things and no case for a kind of shape.
//!
//! (Before, each kind of shape had its one way of holding, found again each frame from where
//! the load was: the wrists bent up to 128° to do as it said, and the hand slid about.)

use super::hands::Hold;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::borne;
use creeer_sim::carry::SLENDER;

/// A load in the hands, as the client draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    /// Which it is (the caller's key: an entity).
    pub id: u32,
    /// Its frame as drawn (its node 0's).
    pub frame: Frame64,
    /// The box about it in that frame: its centre and half extents (m).
    pub centre: DVec3,
    pub half: DVec3,
    /// The point the hands hold (its frame), and in one hand (the right) or two.
    pub grip: DVec3,
    pub one_hand: bool,
    /// Its shape's corners in its frame, for a hull (a rock, a tapered stick): the hands
    /// go to these real surface points, not to the corners of the box about them (which
    /// float off a rounded or irregular shape). Empty for a box (its box is its shape),
    /// a solid and a structure (their box stands in). Shared (`Arc`): built once per
    /// shape and cloned by pointer into each frame's load, never copied per frame.
    pub points: std::sync::Arc<[DVec3]>,
    /// Its radius (m) if it is a sphere: the surface is analytic, at that radius from
    /// `centre` (the box about a ball puts a hand a corner's distance off it).
    pub ball: Option<f64>,
    /// The part of it to go down between a vice's jaws, where no hand holds it: up from there in
    /// its frame, and how far that way the jaws' top is (m).
    pub sunk: Option<(DVec3, f64)>,
}

/// Where a hand holds: how its fingers close, and its hold's frame (where `HandShape::rest`'s
/// frame of that hold goes): in the load's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub hold: Hold,
    pub frame: Frame64,
}

/// The body that reaches: its torso as drawn, its up and the way it faces.
#[derive(Clone, Copy, Debug)]
pub struct Reaching {
    pub torso: Frame64,
    pub up: DVec3,
    pub forward: DVec3,
}

impl Load {
    /// How far a point of it (its frame) is over the jaws it goes into (m; none: into none).
    pub(super) fn over_jaws(&self, at: DVec3) -> Option<f64> {
        self.sunk.map(|(up, top)| up.dot(at) - top)
    }

    /// The point held, in the world.
    pub fn held(&self) -> DVec3 {
        self.frame.transform_point(self.grip)
    }

    /// Its long axis (an index of its frame's axes), half length and section's radius (m), if
    /// it is slender: the moments of the box about it (as of any uniform body of its shape) the
    /// server's test.
    pub(super) fn slender(&self) -> Option<(usize, f64, f64)> {
        let h = self.half.to_array();
        let square = |k: usize| h[k % 3] * h[k % 3];
        let moments = [0, 1, 2].map(|k| square(k + 1) + square(k + 2));
        let k = (0..3).fold(0, |m, k| if moments[k] < moments[m] { k } else { m });
        let largest = moments.iter().copied().fold(0.0, f64::max);
        (moments[k] < SLENDER * largest).then(|| (k, h[k], h[(k + 1) % 3].max(h[(k + 2) % 3])))
    }

    /// The box about it, its corners about the point held.
    fn box_corners(&self) -> [DVec3; 8] {
        std::array::from_fn(|k| {
            let s = |b: usize| if k & b == 0 { -1.0 } else { 1.0 };
            self.centre - self.grip + self.half * DVec3::new(s(1), s(2), s(4))
        })
    }

    /// Where it will be carried by a body whose centre is at `centre` (`borne::place`), turned
    /// as it is: a hold is chosen for how it will be carried, not for how it lies as it is taken.
    pub fn borne(&self, centre: DVec3, up: DVec3, forward: DVec3) -> Frame64 {
        let turn = self.frame.rotation;
        let corners = self.box_corners();
        let at = borne::place(centre, up, forward, (&corners, turn), self.one_hand);
        Frame64::new(at - turn * self.grip, turn)
    }
}

impl super::State {
    /// Whether `load` has begun to go into a vice, or is turned to go in otherwise, with a hand
    /// where the jaws will be.
    pub(super) fn goes_in(&mut self, load: &Load) -> bool {
        let same = match (self.sunk, load.sunk) {
            (Some(a), Some(b)) => a.0.angle_between(b.0) < 0.05 && (a.1 - b.1).abs() < 0.01,
            (was, now) => was == now,
        };
        if same {
            return false;
        }
        self.sunk = load.sunk;
        (self.chosen.iter().flatten())
            .filter_map(|c| load.over_jaws(c.frame.position))
            .any(|over| over < choose::HAND_HALF)
    }
}

/// `from` slid towards `to` by `dt`: at most `fastest` (m/s) and `turning` (rad/s).
pub(super) fn slide(
    from: Frame64,
    to: Frame64,
    (fastest, turning): (f64, f64),
    dt: f64,
) -> Frame64 {
    if from == to {
        return to;
    }
    let off = to.position - from.position;
    let position = from.position + off.clamp_length_max(fastest * dt);
    let angle = from.rotation.angle_between(to.rotation);
    let share = if angle > 1e-9 {
        (turning * dt / angle).min(1.0)
    } else {
        1.0
    };
    let rotation: DQuat = from.rotation.slerp(to.rotation, share);
    Frame64::new(position, rotation)
}

#[path = "grasp_choose.rs"]
mod choose;
#[path = "grasp_shape.rs"]
mod shape;
pub use shape::Shape;

#[cfg(test)]
#[path = "grasp_tests.rs"]
mod tests;
