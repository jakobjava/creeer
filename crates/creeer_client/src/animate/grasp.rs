//! Where the hands hold a load (G2.10, ADR-0036), from what the server tells of it (the point
//! held, one hand or two: `creeer_net::entity::Carried`) and its shape as drawn:
//!
//! - **One hand**: the right, at the point held.
//! - **Two on a pole** (a load whose least moment is under a tenth of its largest, `carry::SLENDER`):
//!   along its long axis, `carry::hands_span` apart about the point held (the span the server's
//!   torque law assumes), each closed round it as G1.4b closes a hand on a handle. A squared
//!   section (a box beam, no hull points) is gripped on its faces instead (`on_beam`): palms
//!   under its lowest face at its real half-extent there — no round handle exists to close on.
//! - **Two on a box** (one: the right): on its sides across the body, the fingers curled under
//!   its bottom, as people hold a box without handles (`hands_rest.rs`); a box on the ground, or
//!   deeper below the point held than the forearms reach down its sides, flat on its sides at
//!   the point held's height.
//!
//! Each hand's thumb and index point the way the body's middle, front and up lie (overhand on
//! a pole across the body, the thumb up a pole held upright), its fingers on along the way the
//! arm reaches.

use super::hands::{HandShape, Hold};
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::carry::{SLENDER, hands_span};

/// The thickest handle the fingers close round (m, its radius): 50 mm across, the thickest of
/// Kong and Lowe's handles (2005; the most comfortable 30–40 mm). A thicker pole has the hand
/// laid on it, closed on as much of it.
pub const WRAP_MOST: f64 = 0.025;
/// Half a gloved hand's breadth across the knuckles (m: men's hand breadth about 85–90 mm):
/// a hand stays that far within a load's ends.
const HAND_HALF: f64 = 0.045;
/// How far below the point held the hands go under a box's bottom (m): about a forearm's
/// reach down its sides from where the hands hold it; deeper, they hold its sides flat.
const UNDER: f64 = 0.3;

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
}

/// Where a hand holds: how its fingers close, and its hold's frame in the world (where
/// `HandShape::rest`'s frame of that hold goes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub hold: Hold,
    pub frame: Frame64,
}

/// The body that reaches: where each arm reaches from (its shoulder; right, left), its up and
/// the way it faces.
#[derive(Clone, Copy, Debug)]
pub struct Reaching {
    pub from: [DVec3; 2],
    pub up: DVec3,
    pub forward: DVec3,
}

impl Load {
    /// The point held, in the world.
    pub fn held(&self) -> DVec3 {
        self.frame.transform_point(self.grip)
    }

    /// Its long axis (an index of its frame's axes), half length and section's radius (m), if
    /// it is slender: the moments of the box about it (as of any uniform body of its shape) the
    /// server's test.
    fn slender(&self) -> Option<(usize, f64, f64)> {
        let h = self.half.to_array();
        let square = |k: usize| h[k % 3] * h[k % 3];
        let moments = [0, 1, 2].map(|k| square(k + 1) + square(k + 2));
        let k = (0..3).fold(0, |m, k| if moments[k] < moments[m] { k } else { m });
        let largest = moments.iter().copied().fold(0.0, f64::max);
        (moments[k] < SLENDER * largest).then(|| (k, h[k], h[(k + 1) % 3].max(h[(k + 2) % 3])))
    }

    /// The hull's end rings along axis `k` (`(a_lo, r_lo, a_hi, r_hi)`, m about the
    /// middle): scanned once per reach, not once per hand.
    fn rings(&self, k: usize) -> Option<(f64, f64, f64, f64)> {
        if self.points.is_empty() {
            return None;
        }
        let axis = DVec3::AXES[k];
        let ring = |want_lo: bool| {
            let (mut best_a, mut best_r) = if want_lo {
                (f64::INFINITY, 0.0)
            } else {
                (f64::NEG_INFINITY, 0.0)
            };
            for p in self.points.iter() {
                let lp = *p - self.centre;
                let a = lp.dot(axis);
                let r = (lp - axis * a).length();
                let better = if want_lo {
                    a < best_a - 1e-12 || ((a - best_a).abs() <= 1e-12 && r > best_r)
                } else {
                    a > best_a + 1e-12 || ((a - best_a).abs() <= 1e-12 && r > best_r)
                };
                if better {
                    (best_a, best_r) = (a, r);
                }
            }
            (best_a, best_r)
        };
        let (a_lo, r_lo) = ring(true);
        let (a_hi, r_hi) = ring(false);
        Some((a_lo, r_lo, a_hi, r_hi))
    }

    /// The section radius (m) at `t` along axis `k` from the middle: a sphere's radius, a
    /// hull's ring radii interpolated between its ends (a tapered stick's thin end held
    /// thin), never more than the box's `fallback` (a square section's corner stands
    /// farther than its face, and the palm lies on the face).
    fn radius_at(
        &self,
        _k: usize,
        fallback: f64,
        t: f64,
        rings: Option<(f64, f64, f64, f64)>,
    ) -> f64 {
        if let Some(r) = self.ball {
            return r;
        }
        let Some((a_lo, r_lo, a_hi, r_hi)) = rings else {
            return fallback;
        };
        let at = if a_hi - a_lo < 1e-12 {
            r_lo.max(r_hi)
        } else {
            let share = ((t - a_lo) / (a_hi - a_lo)).clamp(0.0, 1.0);
            r_lo + (r_hi - r_lo) * share
        };
        at.min(fallback)
    }

    /// The shape's surface point nearest the box's point `ideal` (in its frame): on the
    /// sphere at its radius, at a hull's nearest corner (a rock's protrusion a hand
    /// takes), the ideal itself for a box (already on its face).
    fn surface_point(&self, ideal: DVec3) -> DVec3 {
        if let Some(r) = self.ball {
            return self.centre + (ideal - self.centre).normalize_or(DVec3::X) * r;
        }
        self.points
            .iter()
            .min_by(|a, b| {
                (*a - ideal)
                    .length_squared()
                    .total_cmp(&(*b - ideal).length_squared())
            })
            .copied()
            .unwrap_or(ideal)
    }

    /// Where each hand holds it (right, left; the left none in one hand), `body` reaching, each
    /// hand shaped `hands`; `clear` says whether a point is clear of the ground beneath it (the
    /// fingers get under a box only when it is off the ground).
    pub fn reaches(
        &self,
        body: &Reaching,
        hands: &[HandShape; 2],
        clear: &dyn Fn(DVec3) -> bool,
    ) -> [Option<Reach>; 2] {
        match self.slender() {
            // Squared beam in two hands (box is its shape): face grip; round hulls keep on_pole.
            Some(pole) if !self.one_hand && self.ball.is_none() && self.points.is_empty() => {
                self.on_beam(pole, body, hands, clear)
            }
            Some(pole) => self.on_pole(pole, body, hands),
            None => {
                let side = |s: usize| Some(self.on_side(s, body, &hands[s], clear));
                [side(0), if self.one_hand { None } else { side(1) }]
            }
        }
    }

    /// On a pole along axis `k`, `half` long either side of its middle, `radius` round.
    fn on_pole(
        &self,
        (k, half, radius): (usize, f64, f64),
        body: &Reaching,
        hands: &[HandShape; 2],
    ) -> [Option<Reach>; 2] {
        let local = DVec3::AXES[k];
        let along = (self.grip - self.centre).dot(local);
        let room = (half - HAND_HALF).max(0.0);
        // Along it from its middle: the right hand at the point held; two apart about it, kept
        // on the pole (squeezed on a short one).
        let at: Vec<f64> = if self.one_hand {
            vec![along.clamp(-room, room)]
        } else {
            let apart = hands_span(2.0 * half).min(2.0 * room);
            let lo = (along - 0.5 * apart).clamp(-room, room - apart);
            vec![lo, lo + apart]
        };
        let world = |t: f64| self.frame.transform_point(self.centre + local * t);
        let axis = self.frame.rotation * local;
        let points: Vec<DVec3> = at.into_iter().map(world).collect();
        // Each hand to the nearer (two: the pairing the shoulders reach the less far for).
        let order = match points.as_slice() {
            [a, b] => nearer(*a, *b, body).map(Some),
            [a] => [Some(*a), None],
            _ => [None, None],
        };
        let rings = self.rings(k);
        std::array::from_fn(|s| {
            let on_axis = order[s]?;
            // This hand's place along the pole (from its middle), and the pole's section
            // radius there: a tapered stick is thin where it is held by the end, and the
            // palm and fingers must close on that, not on the thick end's radius.
            let t = (self.frame.inverse().transform_point(on_axis) - self.centre).dot(local);
            let local_radius = self.radius_at(k, radius, t, rings);
            let wrap = local_radius.min(WRAP_MOST);
            // (To the millimetre: the fingers' closing is worked out once a radius.)
            let wrap = (wrap * 1e3).round() * 1e-3;
            let y = thumb_way(axis, s, body);
            let z = (on_axis - body.from[s])
                .reject_from(y)
                .try_normalize()
                .unwrap_or_else(|| {
                    // Shoulder→grip along the pole (vertical over a shoulder): z from the
                    // body's forward rejected from the axis, never an arbitrary orthonormal.
                    body.forward.reject_from(y).normalize_or(
                        (-body.up)
                            .reject_from(y)
                            .normalize_or(y.any_orthonormal_vector()),
                    )
                });
            let x = y.cross(z);
            // The palm on the pole's surface, its axis that far on the palm's side.
            let palm = x * hands[s].palm_sign();
            Some(Reach {
                hold: Hold::Grip(wrap),
                frame: frame(on_axis - palm * (local_radius - wrap), x, y, z),
            })
        })
    }

    /// Two hands on a squared beam along axis `k`: palms under its lowest face (most `-up`, else toward
    /// the body when vertical), `hands_span(length)` apart, origin on that face at its real half-extent.
    fn on_beam(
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
        let order = nearer(at(lo), at(lo + apart), body);
        std::array::from_fn(|s| {
            let on_face = order[s];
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

    /// Hand `s` (0 the right) on the box's side that way across the body: under its bottom edge
    /// if that is within [`UNDER`] below the point held and off the ground (`clear`), else
    /// flat on the side at the point held's height (as people take a box up from the ground by
    /// its sides, before they get their fingers under it).
    fn on_side(
        &self,
        s: usize,
        body: &Reaching,
        hand: &HandShape,
        clear: &dyn Fn(DVec3) -> bool,
    ) -> Reach {
        let q = self.frame.rotation;
        let left = body.up.cross(body.forward).normalize_or(DVec3::X);
        let way = if s == 0 { -left } else { left };
        let face = |dir: DVec3, skip: Option<usize>| {
            let k = (0..3)
                .filter(|&k| Some(k) != skip)
                .max_by(|&a, &b| {
                    let d = |k: usize| (q * DVec3::AXES[k]).dot(dir).abs();
                    d(a).total_cmp(&d(b))
                })
                .unwrap_or(0);
            let sign = (q * DVec3::AXES[k]).dot(dir).signum();
            (k, if sign == 0.0 { 1.0 } else { sign })
        };
        let (i, si) = face(way, None);
        let (j, sj) = face(-body.up, Some(i));
        let k = 3 - i - j;
        let (c, h) = (self.centre.to_array(), self.half.to_array());
        let mut at = [0.0; 3];
        at[i] = c[i] + si * h[i];
        at[j] = c[j] + sj * h[j];
        // Along the edge: between the point held and the middle, a hand's half within its ends.
        let room = (h[k] - HAND_HALF).max(0.0);
        at[k] = c[k] + (0.5 * (self.grip[k] + c[k]) - c[k]).clamp(-room, room);
        // On the real surface, not the box's corner: a ball's or rock's box corner
        // stands off the shape by up to (√2−1)·half, and the hand floated there.
        let edge = self
            .frame
            .transform_point(self.surface_point(DVec3::from_array(at)));
        let (side, bottom) = (q * DVec3::AXES[i] * si, q * DVec3::AXES[j] * sj);
        // The palm into the box through its side, the fingers on down it.
        let x = -side * hand.palm_sign();
        let (z, y) = (bottom, bottom.cross(x));
        let depth = (self.held() - edge).dot(body.up);
        if depth <= UNDER && clear(edge) {
            return Reach {
                hold: Hold::Edge,
                frame: frame(edge, x, y, z),
            };
        }
        // Up the side from its bottom edge to the point held's height, kept a hand's half within
        // the side (its middle on a side shorter than a hand).
        let height = 2.0 * h[j];
        let up_side = depth.clamp(
            HAND_HALF.min(0.5 * height),
            (height - HAND_HALF).max(0.5 * height),
        );
        Reach {
            hold: Hold::Open,
            frame: frame(edge - bottom * up_side, x, y, z),
        }
    }
}

/// Two grip points paired to shoulders (right, left) as they reach the less far combined.
fn nearer(a: DVec3, b: DVec3, body: &Reaching) -> [DVec3; 2] {
    let d = |p: DVec3, s: usize| (p - body.from[s]).length();
    if d(a, 0) + d(b, 1) <= d(b, 0) + d(a, 1) {
        [a, b]
    } else {
        [b, a]
    }
}

/// Which way hand `s`'s thumb and index point along a pole whose axis is `axis`: towards the
/// body's middle, front and up as near as the pole lets them.
fn thumb_way(axis: DVec3, s: usize, body: &Reaching) -> DVec3 {
    let left = body.up.cross(body.forward).normalize_or(DVec3::X);
    let middle = if s == 0 { left } else { -left };
    let towards = middle + body.forward + body.up;
    if axis.dot(towards) < 0.0 { -axis } else { axis }
}

/// The frame at `at` whose axes are `x`, `y` and `z`.
fn frame(at: DVec3, x: DVec3, y: DVec3, z: DVec3) -> Frame64 {
    Frame64::new(at, DQuat::from_mat3(&DMat3::from_cols(x, y, z)).normalize())
}

#[cfg(test)]
#[path = "grasp_tests.rs"]
mod tests;
