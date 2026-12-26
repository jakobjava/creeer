//! The hold chosen for the hand (ADR-0128, decision 2). A palm is laid on the surface facing
//! into the load from a set of ways round it, turned a set of ways about that; each is costed by
//! the arm that would hold it so (`arms::Reached::easiest`) and by what makes a hold a good one:
//! the palms under or either side of what is heavy, the fingers able to get round, a stick
//! across the fist, the forearm clear of the load. The least costly is the hold.

use super::super::arms::{Reached, in_trunk};
use super::super::hands::{HandShape, Hands, Hold};
use super::{Load, Reach, Reaching, Shape};
use creeer_math::Frame64;
use creeer_math::glam::{DMat3, DQuat, DVec3};
use creeer_sim::carry::hands_span;

/// Half a gloved hand's breadth across the knuckles (m: men's hand breadth about 85–90 mm):
/// a hand stays that far within a load's ends.
pub(super) const HAND_HALF: f64 = 0.045;
/// From the knuckles back to the middle of the palm (m).
const PALM_MID: f64 = 0.045;
/// The turns of the hand about the palm's normal tried: so many either way, so far apart (rad).
const TURNS: i32 = 6;
const TURN_STEP: f64 = std::f64::consts::PI / 12.0;
/// The elbow's places tried for each.
const ELBOWS: u32 = 7;
/// A section this thick or less (m, its half) is held across the fist, as a handle.
const HANDLE: f64 = 0.04;
/// What a hold's faults cost beside the arm's strain (about 1 a joint at its range): a metre
/// short; the palms above what both carry, and not either side of it; the breadth the fingers
/// must span over what they can; a stick askew in the fist; the forearm in the load.
const SHORT: f64 = 60.0;
const OVER: (f64, f64) = (0.6, 1.6);
/// A palm across an edge of a thing with few faces, not on one of them.
const EDGE: f64 = 0.35;
const ASIDE: f64 = 0.5;
const BREADTH: f64 = 0.4;
const ASKEW: f64 = 3.0;
const THROUGH: f64 = 60.0;
/// A hand in or under the ground is no hold.
const GROUND: f64 = 20.0;
/// How far a hand's fingertips are from its palm's middle, bent on what it holds (m).
const FINGERS: f64 = 0.14;
/// A forearm's half thickness in its sleeve (m).
const SLEEVE: f64 = 0.045;

/// What one hand's hold is sought for.
struct Sought<'a> {
    load: &'a Load,
    /// Where the load is while it is held so (the world).
    frame: Frame64,
    shape: &'a Shape,
    body: &'a Reaching,
    side: usize,
    rest: Frame64,
    palm: f64,
    /// It lies on the ground: no hand under it.
    grounded: bool,
}

/// A hold and its cost.
type Found = (f64, Frame64);

impl Load {
    /// Each hand's hold (right, left; the left none in one hand) in the load's frame, chosen
    /// for the load at `frame` and `body`, the fingers closed on it if the hands have any.
    pub fn choose(
        &self,
        frame: Frame64,
        shape: &Shape,
        body: &Reaching,
        (hands, fingers): (&[HandShape; 2], Option<&Hands>),
        grounded: bool,
    ) -> [Option<Reach>; 2] {
        std::array::from_fn(|side| {
            if side == 1 && self.one_hand {
                return None;
            }
            self.choose_with(side, frame, shape, body, (hands, fingers), grounded)
        })
    }

    /// Hand `side`'s hold on it, chosen as [`Self::choose`]'s.
    pub fn choose_with(
        &self,
        side: usize,
        frame: Frame64,
        shape: &Shape,
        body: &Reaching,
        (hands, fingers): (&[HandShape; 2], Option<&Hands>),
        grounded: bool,
    ) -> Option<Reach> {
        let hand = &hands[side];
        let sought = Sought {
            load: self,
            frame,
            shape,
            body,
            side,
            rest: hand.rest(Hold::Open),
            palm: hand.palm_sign(),
            grounded,
        };
        let (_, at) = sought.best()?;
        let hold = fingers.map_or(Hold::Open, |f| {
            // The load's surface seen from the hand at rest.
            let to_load = at * hand.rest(Hold::Open).inverse();
            Hold::Fitted(f.fit(side, &|p| shape.apart(to_load.transform_point(p))))
        });
        Some(Reach { hold, frame: at })
    }
}

impl Sought<'_> {
    /// The points a palm is sought about (the load's frame), and the axis of a stick.
    fn about(&self) -> (Vec<DVec3>, Option<DVec3>) {
        let load = self.load;
        let left = self.body.up.cross(self.body.forward).normalize_or(DVec3::X);
        let out = if self.side == 0 { -left } else { left };
        let back = self.frame.rotation.inverse();
        if let Some((k, half, _)) = load.slender() {
            let axis = DVec3::AXES[k];
            let along = (load.grip - load.centre).dot(axis);
            let room = (half - HAND_HALF).max(0.0);
            let world = self.frame.rotation * axis;
            let stands = world.dot(self.body.up).abs() > 0.7;
            let t = if load.one_hand {
                along.clamp(-room, room)
            } else {
                // Two apart about the point held (standing, the right hand above).
                let apart = hands_span(2.0 * half).min(2.0 * room);
                let apart = if stands { apart.min(0.4) } else { apart };
                let lo = (along - 0.5 * apart).clamp(-room, room - apart);
                let way = if stands {
                    self.body.up * if self.side == 0 { 1.0 } else { -1.0 }
                } else {
                    out
                };
                if world.dot(way) > 0.0 { lo + apart } else { lo }
            };
            return (vec![load.centre + axis * t], Some(axis));
        }
        // (Half in a vice, the middle of its sides is down at the jaws: higher up on them, too.)
        let higher = load.sunk.map(|(up, top)| {
            let mid = 0.5 * (top + self.shape.support(up));
            load.grip + up * (mid - up.dot(load.grip)).max(0.0)
        });
        if load.one_hand {
            return (
                [Some(load.grip), higher].into_iter().flatten().collect(),
                None,
            );
        }
        // Both hands: from its middle out towards this hand's side.
        let toward = back * out;
        let k = (0..3).fold(0, |m, k| {
            if toward[k].abs() > toward[m].abs() {
                k
            } else {
                m
            }
        });
        let axis = DVec3::AXES[k] * toward[k].signum();
        let room = (load.half[k] - HAND_HALF).max(0.0);
        let points = [0.0, 0.5, 1.0].map(|t| load.centre + axis * (room * t));
        (points.to_vec(), None)
    }

    /// The ways out of the load a palm lies on it from (its frame): its own faces if they are
    /// few, and 26 ways about the body.
    fn ways(&self) -> Vec<DVec3> {
        let b = self.body;
        let left = b.up.cross(b.forward).normalize_or(DVec3::X);
        let back = self.frame.rotation.inverse();
        let mut ways: Vec<DVec3> = Vec::with_capacity(32);
        if self.shape.planes.len() <= 12 {
            ways.extend(self.shape.planes.iter().map(|p| p.0));
        }
        for i in 0..27 {
            let v = DVec3::new(
                f64::from(i % 3) - 1.0,
                f64::from(i / 3 % 3) - 1.0,
                f64::from(i / 9) - 1.0,
            );
            if let Some(v) = v.try_normalize() {
                ways.push(back * (left * v.x + b.up * v.y + b.forward * v.z));
            }
        }
        ways
    }

    fn best(&self) -> Option<Found> {
        let (points, axis) = self.about();
        let ways = self.ways();
        let mut best: Option<Found> = None;
        for c in points {
            for &m in &ways {
                // A stick's ends are not held on their ends.
                if axis.is_some_and(|a| a.dot(m).abs() > 0.5) {
                    continue;
                }
                self.on(c, m, axis, &mut best);
            }
        }
        best
    }

    /// The holds with the palm on the surface out from `c` along `m` (the load's frame), the
    /// best of them and `best` left in it.
    fn on(&self, c: DVec3, m: DVec3, axis: Option<DVec3>, best: &mut Option<Found>) {
        let m = axis.map_or(m, |a| m.reject_from(a).normalize_or(m));
        let high = self.shape.support(m);
        let over = c + m * (high - m.dot(c));
        let on = self.shape.nearest(over, Some((-m, 0.003 - high)));
        let on = on + m * (high - m.dot(on));
        let world_m = self.frame.rotation * m;
        let up = self.body.up;
        let left = up.cross(self.body.forward).normalize_or(DVec3::X);
        let out = if self.side == 0 { -left } else { left };
        let mut fault = 0.0;
        let above = world_m.dot(up);
        if self.load.one_hand {
            fault += OVER.0 * above - ASIDE * world_m.dot(out);
        } else {
            fault += OVER.1 * above - ASIDE * world_m.dot(out);
        }
        if self.shape.planes.len() <= 12 && self.shape.planes.iter().all(|p| p.0.dot(m) < 0.99) {
            fault += EDGE;
        }
        if self.grounded && above < -0.3 {
            fault += GROUND;
        }
        // Nor one with the hand's edge in it: on a thin thing the palm lies on top.
        if self.grounded {
            let down = self.frame.rotation.inverse() * -up;
            let clear = self.shape.support(down) - down.dot(on);
            let edge = HAND_HALF * (1.0 - above * above).max(0.0).sqrt();
            fault += GROUND * ((edge - clear) / HAND_HALF).max(0.0);
        }
        // Nor one between a vice's jaws: the arm went through the front one; 2026-12-26.
        if let Some(over) = self.load.over_jaws(on) {
            fault += GROUND * ((HAND_HALF - over) / HAND_HALF).max(0.0);
        }
        // The fingers from where the arm comes from, on along the surface, turned about.
        let from = (self.body.torso).transform_point(DVec3::new(
            if self.side == 0 { -0.2 } else { 0.2 },
            1.2,
            0.0,
        ));
        let to = (self.frame.rotation.inverse() * (self.frame.transform_point(on) - from))
            .reject_from(m)
            .try_normalize()
            .unwrap_or_else(|| m.any_orthonormal_vector());
        let handle = axis.filter(|_| self.load.slender().is_some_and(|s| s.2 <= HANDLE));
        if let Some(a) = handle {
            // Across the fist, either way.
            let f = a.cross(m).normalize();
            for z in [f, -f] {
                self.turned((on, m, z), fault, axis, best);
            }
            return;
        }
        for k in -TURNS..=TURNS {
            let z = DQuat::from_axis_angle(m, f64::from(k) * TURN_STEP) * to;
            self.turned((on, m, z), fault, axis, best);
        }
    }

    /// The hold with the palm at `on` facing in against `m`, the fingers along `z` (the load's
    /// frame), with `fault` against it so far.
    fn turned(
        &self,
        (on, m, z): (DVec3, DVec3, DVec3),
        fault: f64,
        axis: Option<DVec3>,
        best: &mut Option<Found>,
    ) {
        let mut fault = fault;
        if self.grounded {
            // Fingers pointing down end above the ground.
            let down = self.frame.rotation.inverse() * -self.body.up;
            let clear = self.shape.support(down) - down.dot(on + z * FINGERS);
            fault += GROUND * (-clear / FINGERS).max(0.0);
        }
        if let Some(over) = self.load.over_jaws(on + z * FINGERS) {
            fault += GROUND * (-over / FINGERS).max(0.0);
        }
        let x = -m * self.palm;
        let y = z.cross(x);
        // A narrow thing lies at the fingers' roots, for them to close round; a broad one
        // against the whole palm.
        let breadth = 0.5 * (self.shape.support(z) + self.shape.support(-z));
        let back = breadth.min(PALM_MID);
        let turn = DQuat::from_mat3(&DMat3::from_cols(x, y, z)).normalize();
        let at = Frame64::new(on + z * back, turn);
        let mut cost = fault + BREADTH * (breadth / PALM_MID).min(2.0);
        if let Some(a) = axis {
            cost += ASKEW * (1.0 - y.dot(a).abs());
        }
        if best.is_some_and(|b| b.0 <= cost) {
            return;
        }
        let held = self.frame * at;
        let arm = Reached {
            side: self.side,
            torso: &self.body.torso,
            rest: self.rest,
            held,
            up: self.body.up,
            forward: self.body.forward,
        };
        let (strain, swivel) = arm.easiest(ELBOWS);
        cost += strain;
        if best.is_some_and(|b| b.0 <= cost) {
            return;
        }
        let ([elbow, wrist], short) = arm.forearm(swivel);
        cost += SHORT * short;
        let into = self.frame.inverse();
        let through = [0.3, 0.6, 0.9]
            .map(|t| SLEEVE - self.shape.apart(into.transform_point(elbow.lerp(wrist, t))))
            .into_iter()
            .fold(0.0, f64::max);
        let hand = held.transform_point(DVec3::NEG_Z * PALM_MID);
        cost += THROUGH * through + 25.0 * in_trunk(&self.body.torso, hand);
        if best.is_none_or(|b| cost < b.0) {
            *best = Some((cost, at));
        }
    }
}
