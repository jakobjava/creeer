//! The own body as drawn, measured (ADR-0128): how far the wrists bend and the forearms turn,
//! how deep an arm is in the trunk, how deep the fingers are in what they hold and how far the
//! palm is off it. What a person sees as "contorted" or "inside the hand", as numbers.

use super::People;
use crate::animate::grasp::Load;
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::hull::Hull;
use creeer_sim::character::bones;

/// Each side's upper arm, forearm and hand (the ragdoll's segments).
const ARM: [[usize; 3]; 2] = [[3, 4, 5], [9, 10, 11]];

/// One arm as drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct Arm {
    /// The hand's bend off the forearm, and its turn about it, from standing at ease (degrees).
    pub wrist: f64,
    pub turned: f64,
    /// The elbow's bend from standing at ease (degrees).
    pub elbow: f64,
    /// How deep the forearm or hand is in the trunk (m; 0 clear).
    pub in_trunk: f64,
    /// How deep the fingers are in what is held, and how near the palm is to it (m).
    pub fingers_in: f64,
    pub palm_off: f64,
}

/// How deep `p` is in what is held (m, negative outside), in the world.
pub fn depth(load: &Load, hull: Option<&Hull>, p: DVec3) -> f64 {
    let local = load.frame.inverse().transform_point(p) - load.centre;
    if let Some(r) = load.ball {
        return r - local.length();
    }
    match hull {
        Some(h) => {
            let q = local + load.centre;
            (h.faces().iter())
                .map(|f| f.offset - f.normal.dot(q))
                .fold(f64::MAX, f64::min)
        }
        None => (load.half - local.abs()).min_element(),
    }
}

/// The hull of what is held, in its own frame, if it is one.
pub fn hull(load: &Load) -> Option<Hull> {
    let (h, at) = Hull::new(&load.points).ok()?;
    Some(h.about(-at))
}

/// `turn` as a bend off `axis` and a turn about it (degrees).
fn split(turn: DQuat, axis: DVec3) -> (f64, f64) {
    let bend = (turn * axis).angle_between(axis);
    let back = DQuat::from_rotation_arc(turn * axis, axis) * turn;
    let about = 2.0 * creeer_math::det::atan2(back.xyz().dot(axis), back.w);
    let about =
        (about + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    (bend.to_degrees(), about.to_degrees())
}

/// How deep `p` is in the trunk: the torso's and the pelvis's boxes as upright elliptic columns.
pub fn in_trunk(bones: &[Frame64], p: DVec3) -> f64 {
    let half = [
        DVec3::new(0.152, 0.127, 0.107),
        DVec3::new(0.134, 0.229, 0.109),
    ];
    let centres = bones::centres();
    (0..2)
        .map(|k| {
            let q = bones[k].inverse().transform_point(p) - centres[k];
            let round = DVec3::new(q.x / half[k].x, 0.0, q.z / half[k].z).length();
            let side = (1.0 - round) * half[k].x.min(half[k].z);
            side.min(half[k].y - q.y.abs())
        })
        .fold(f64::MIN, f64::max)
}

impl People {
    /// Where what the player's own free hand steadies is, while it does.
    pub fn steadied(&self) -> Option<DVec3> {
        self.animator.steadied(self.own?)
    }

    /// The hands' fingers, if the model has any (the style board's grips).
    pub fn hands(&self) -> Option<&crate::animate::hands::Hands> {
        self.hands.as_ref()
    }

    /// What person `key` strikes with and where it is, swung in its hand, if it is.
    pub fn wielded(&self, key: u32) -> Option<(u32, Frame64)> {
        self.animator.wielded(key)
    }

    /// The own body's arms (right, left) as last drawn, holding `load`.
    pub fn own_arms(&self, load: Option<&Load>) -> Option<[Arm; 2]> {
        let (bones, holds) = self.own_drawn.as_ref()?;
        let hands = self.hands.as_ref()?;
        let fingers = hands.pose(bones, *holds);
        let names = bones::finger_bones();
        let heads: Vec<DVec3> = (names.iter())
            .filter_map(|n| self.model.bones.iter().find(|b| b.name == *n))
            .map(|b| DVec3::from(b.head.map(f64::from)))
            .collect();
        let (joints, centres) = (bones::joints(), bones::centres());
        let hull = load.and_then(hull);
        Some(std::array::from_fn(|s| {
            let [upper, fore, hand] = ARM[s].map(|k| bones[k]);
            let along = (joints[crate::animate::skeleton::ELBOW[s] + 1].2
                - joints[crate::animate::skeleton::ELBOW[s]].2)
                .normalize();
            let (wrist, turned) = split(fore.rotation.inverse() * hand.rotation, along);
            // Half the hand's turn is drawn as the forearm's own, past the elbow's hinge (a turn
            // about x, which the forearm's own does not change the way of): both counted.
            let bent = upper.rotation.inverse() * fore.rotation;
            let flat = |v: DVec3| creeer_math::det::atan2(v.z, v.y);
            let elbow = flat(bent * along) - flat(along);
            let (_, own) = split(DQuat::from_rotation_x(-elbow) * bent, along);
            let turned = turned + own;
            let elbow = elbow.to_degrees().abs();
            let elbow_at = joints[crate::animate::skeleton::ELBOW[s]].2;
            let wrist_at = joints[crate::animate::skeleton::ELBOW[s] + 1].2;
            let in_trunk = (0..=10)
                .map(|i| fore.transform_point(elbow_at.lerp(wrist_at, f64::from(i) / 10.0)))
                .chain([hand.transform_point(centres[ARM[s][2]])])
                .map(|p| in_trunk(bones, p) + 0.03)
                .fold(0.0, f64::max);
            let (mut fingers_in, mut palm_off) = (0.0f64, f64::NAN);
            if let Some(load) = load {
                for digit in 0..5 {
                    for j in 0..3 {
                        let k = s * 15 + digit * 3 + j;
                        let from = heads[k];
                        let to = if j < 2 {
                            heads[k + 1]
                        } else {
                            from + (from - heads[k - 1]) / 1.3
                        };
                        for i in 0..=4 {
                            let p = fingers[k].transform_point(from.lerp(to, f64::from(i) / 4.0));
                            fingers_in = fingers_in.max(depth(load, hull.as_ref(), p));
                        }
                    }
                }
                let shape = hands.shapes()[s];
                let palm = 0.5 * (shape.wrist + shape.knuckles) + shape.palm * 0.02;
                palm_off = -depth(load, hull.as_ref(), hand.transform_point(palm));
            }
            Arm {
                wrist,
                turned,
                elbow,
                in_trunk,
                fingers_in,
                palm_off,
            }
        }))
    }

    /// The own body's segments as last drawn.
    pub fn own_bones(&self) -> Option<&[Frame64]> {
        self.own_drawn.as_ref().map(|d| d.0.as_slice())
    }

    /// The own body's feet as last drawn: where, and whether down.
    pub fn own_feet(&self, key: u32) -> Option<[(DVec3, bool); 2]> {
        self.animator.feet(key)
    }
}
