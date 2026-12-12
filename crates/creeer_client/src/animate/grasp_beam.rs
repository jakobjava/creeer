//! The face grip on a squared beam (grasp.rs's Load::on_beam), split out for the
//! 400-line limit: palms under the lowest face at the real half-extent, hands_span apart.

use super::{HAND_HALF, Load, Reach, Reaching, frame, nearer, thumb_way};
use crate::animate::hands::{HandShape, Hold};
use creeer_math::glam::DVec3;
use creeer_sim::carry::hands_span;

impl Load {
    /// Hand(s) on a squared beam along axis `k`: palms under its lowest face (most `-up`, else toward
    /// the body when vertical), `hands_span(length)` apart, origin on that face at its real half-extent.
    pub(super) fn on_beam(
        &self,
        (k, half, _radius): (usize, f64, f64),
        body: &Reaching,
        hands: &[HandShape; 2],
        clear: &dyn Fn(DVec3) -> bool,
    ) -> [Option<Reach>; 2] {
        let local = DVec3::AXES[k];
        let along = (self.grip - self.centre).dot(local);
        let room = (half - HAND_HALF).max(0.0);
        let apart = hands_span(2.0 * half).min(2.0 * room);
        let lo = (along - 0.5 * apart).clamp(-room, room - apart);
        let q = self.frame.rotation;
        let axis = q * local;
        // The grip face: lowest first (-up, weighted), then toward the body (-forward).
        let (j, sign) = (0..3)
            .filter(|&j| j != k)
            .flat_map(|j| [(j, 1.0), (j, -1.0)])
            .max_by(|&(a, sa), &(b, sb)| {
                let score = |j: usize, s: f64| {
                    let n = q * DVec3::AXES[j] * s;
                    2.0 * n.dot(-body.up) + n.dot(-body.forward)
                };
                score(a, sa).total_cmp(&score(b, sb))
            })
            .unwrap_or((k, 1.0));
        let face_n = q * DVec3::AXES[j] * sign;
        let at = |t: f64| {
            self.frame.transform_point(
                self.centre + local * t + DVec3::AXES[j] * sign * self.half.to_array()[j],
            )
        };
        let order: [Option<DVec3>; 2] = if self.one_hand {
            [Some(at(along.clamp(-room, room))), None]
        } else {
            nearer(at(lo), at(lo + apart), body).map(Some)
        };
        std::array::from_fn(|s| {
            let on_face = order[s]?;
            // Palm up: thumbs point outward (against `thumb_way`), fingers forward, wrist
            // and forearm on the body side of the beam, never through it.
            let y = -thumb_way(axis, s, body);
            let x = -face_n * hands[s].palm_sign();
            let z = x.cross(y);
            Some(Reach {
                hold: if clear(on_face) {
                    Hold::Edge
                } else {
                    Hold::Open
                },
                frame: frame(on_face, x, y, z),
            })
        })
    }
}
