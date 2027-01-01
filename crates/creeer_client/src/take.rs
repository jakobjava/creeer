//! What Take is on (ADR-0129): the thing whose outline the crosshair is in, though the crosshair
//! itself falls through it, and never the bench it lies on.
//!
//! The user, 2026-12-23: aimed at a saw, a thin frame with the bench showing between its bars,
//! Take took the bench, 40 kg of it, and tore it apart; and with a tool in hand it did nothing.

use crate::bench_camera::measure_top;
use crate::planet_aim::Target;
use crate::planet_view::PlanetView;
use creeer_math::glam::DVec3;
use creeer_net::entity::{Carried, EntityId, Kind, Steadied};
use creeer_net::message::{Command, Part};
use creeer_render::Camera;
use creeer_sim::reach;

/// How far past its outline a thing still counts as aimed at (m).
const ROUND: f64 = 0.015;
/// And what the player's own other hand holds up, half hidden in it (m): they know it is there.
const IN_HAND: f64 = 0.03;
/// Higher over the feet than this (m) a thing lies up on something: over the knee.
const UP: f64 = 0.45;
/// How far behind what the crosshair is on a thing's outline may begin (m).
const BEHIND: f64 = 0.03;

/// The box round all of a thing's pieces, in its own frame (lowest and highest corner).
pub(crate) fn outline(parts: &[Part]) -> Option<(DVec3, DVec3)> {
    parts
        .iter()
        .map(|p| {
            let m = creeer_math::glam::DMat3::from_quat(p.turn);
            let half =
                m.x_axis.abs() * p.half.x + m.y_axis.abs() * p.half.y + m.z_axis.abs() * p.half.z;
            (p.at - half, p.at + half)
        })
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// How far along `way` from `from` the box is met, if it is.
fn met(from: DVec3, way: DVec3, (lo, hi): (DVec3, DVec3)) -> Option<f64> {
    let (mut near, mut far) = (0.0_f64, f64::MAX);
    for k in 0..3 {
        if way[k].abs() < 1e-12 {
            if from[k] < lo[k] || from[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - from[k]) / way[k], (hi[k] - from[k]) / way[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}

impl PlanetView {
    /// Whether that is something built with a top to work at, near or far.
    pub(crate) fn is_bench(&self, t: &Target) -> bool {
        let c = &self.session.connection;
        let look = || {
            let id = t.aimed.body?;
            let Some(Kind::Structure(_)) = c.kinds.get(&id) else {
                return None;
            };
            let (centre, point) = (c.avatar()?.position, t.aimed.point);
            let up = centre.normalize();
            let feet = centre - up * creeer_sim::character::heights().0;
            let tall = (reach::shoulders(centre, up) - feet).dot(up);
            let near = feet + up * tall + (point - feet).reject_from(up);
            measure_top(c, id, c.poses().get(&id).copied()?, point, feet, near)
        };
        look().is_some()
    }

    /// What the player's other hand holds up, if the crosshair is on it or a finger's breadth
    /// beside, before anything behind it (ADR-0170).
    fn in_other_hand(&self, camera: &Camera, on: Option<&Target>) -> Option<Target> {
        let c = &self.session.connection;
        let id = c.own_beside()?;
        let poses = c.poses_shared();
        let load = crate::held_load::load(&Carried::new(id, DVec3::ZERO, true), &c.kinds, &poses)?;
        let into = load.frame.inverse();
        let (from, way) = (
            into.transform_point(camera.position) - load.centre,
            into.rotation * camera.forward(),
        );
        let half = load.half + DVec3::splat(IN_HAND);
        let at = met(from, way, (-half, half))?;
        if on.is_some_and(|t| t.aimed.distance < at || t.aimed.body == Some(id)) {
            return None;
        }
        // (The point of it nearest to the line of sight.)
        let near = from + way * -from.dot(way);
        let own = load.centre + near.clamp(-load.half, load.half);
        let point = load.frame.transform_point(own);
        let avatar = c.avatar()?.position;
        let aimed = creeer_server::client::Aimed {
            body: Some(id),
            point,
            distance: (point - camera.position).length(),
            seen: c.drawn_at(),
        };
        Some(Target {
            what: crate::planet_aim::name(aimed, c),
            from_hands: (point - reach::hands(avatar, avatar.normalize())).length(),
            in_reach: true,
            loose: None,
            tree: None,
            mass: None,
            aimed,
        })
    }

    /// `on`, what the crosshair is on, or what it is as good as on.
    pub(crate) fn meant(&self, camera: &Camera, on: Option<Target>) -> Option<Target> {
        self.in_other_hand(camera, on.as_ref())
            .or_else(|| self.within_outline(camera, on.as_ref()?))
            .or(on)
    }

    /// With empty hands, the thing whose outline the crosshair is in, where the crosshair itself
    /// is on the ground or on something built. The smallest, if several.
    fn within_outline(&self, camera: &Camera, on: &Target) -> Option<Target> {
        let c = &self.session.connection;
        let built =
            (on.aimed.body).is_none_or(|id| matches!(c.kinds.get(&id), Some(Kind::Structure(_))));
        if self.carrying() || !built || on.loose.is_some() || on.tree.is_some() {
            return None;
        }
        let avatar = c.avatar()?;
        let up = avatar.position.normalize();
        let poses = c.poses_shared();
        let (_, id, point) = (c.items.iter())
            .filter_map(|(id, look)| {
                let pose = poses.get(id)?;
                let (lo, hi) = outline(&look.parts)?;
                let own = pose.orientation.inverse();
                let grown = (lo - DVec3::splat(ROUND), hi + DVec3::splat(ROUND));
                let at = met(
                    own * (camera.position - pose.position),
                    own * camera.forward(),
                    grown,
                )?;
                let point = camera.position + camera.forward() * at;
                (at < on.aimed.distance + BEHIND && reach::within(avatar.position, up, point))
                    .then_some(((hi - lo).element_product(), *id, point))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        self.taken_as(id, point, on)
    }

    fn taken_as(&self, id: EntityId, point: DVec3, on: &Target) -> Option<Target> {
        let c = &self.session.connection;
        let avatar = c.avatar()?;
        let look = c.items.get(&id)?;
        // (Taken by its nearest piece: the server asks for a point on it.)
        let pose = c.poses().get(&id).copied()?;
        let own = pose.orientation.inverse() * (point - pose.position);
        let nearest = (look.parts.iter())
            .map(|p| {
                let local = p.turn.inverse() * (own - p.at);
                p.at + p.turn * local.clamp(-p.half, p.half)
            })
            .min_by(|a, b| (*a - own).length().total_cmp(&(*b - own).length()))?;
        let point = pose.position + pose.orientation * nearest;
        let hands = reach::hands(avatar.position, avatar.position.normalize());
        let mut aimed = on.aimed;
        aimed.body = Some(id);
        aimed.point = point;
        Some(Target {
            aimed,
            what: crate::planet_aim::name(aimed, c),
            from_hands: (point - hands).length(),
            in_reach: true,
            loose: None,
            tree: None,
            mass: Some(look.mass),
        })
    }

    /// Whether `point` is up off the ground the player stands on, as on a bench.
    fn off_the_ground(&self, point: DVec3) -> bool {
        let feet = creeer_sim::character::heights().0;
        (self.session.connection.avatar())
            .is_some_and(|a| (point - a.position).dot(a.position.normalize()) > UP - feet)
    }

    /// Whether Take takes that up in the other hand: one hand has something in it (for a
    /// blade, what lies up on a bench is its work: that is not taken up), the other nothing, and it is small and light
    /// enough for that one (ADR-0170).
    pub(crate) fn takes_beside(&self, t: &Target) -> bool {
        let c = &self.session.connection;
        let Some(held) = c.own_carried().filter(|h| h.one_hand) else {
            return false;
        };
        if !t.in_reach || t.tree.is_some() || self.holding.turning_down().is_some() {
            return false;
        }
        if held
            .steadies
            .is_some_and(|s| matches!(s, Steadied::Held(_)))
            || self.has_blade() && self.off_the_ground(t.aimed.point)
        {
            return false;
        }
        let (radius, mass) = match (t.loose, t.aimed.body) {
            (Some(id), _) => match crate::held_load::loose_load(self, id) {
                Some(load) => (load.half.length(), t.mass),
                None => return false,
            },
            (_, Some(id)) if id != held.load => {
                let it = Carried::new(id, DVec3::ZERO, true);
                match crate::held_load::load(&it, &c.kinds, &c.poses()) {
                    Some(load) => (load.half.length(), t.mass),
                    None => return false,
                }
            }
            _ => return false,
        };
        creeer_sim::carry::beside(radius, mass.unwrap_or(0.0))
    }

    /// Take: picks up what the crosshair is on or in the outline of, and puts down what the
    /// hands hold. A bench is worked at, not picked up: it stays.
    pub(crate) fn take(&mut self, camera: &Camera) {
        if self.bench.is_active() {
            return self.leave_bench(camera);
        }
        if let Some(t) = self.aimed_now(camera).filter(|t| self.takes_beside(t)) {
            let command = match (t.loose, t.aimed.body) {
                (Some(loose), _) => {
                    let pocket = false;
                    Command::Pick { loose, pocket }
                }
                (_, body) => Command::Grab(creeer_net::message::Target {
                    body,
                    at: t.aimed.point,
                    seen: t.aimed.seen,
                }),
            };
            self.send(command);
            return;
        }
        // A blade worked by aiming (a knife) still leans over the bench (ADR-0129).
        let c = &self.session.connection;
        let aims = (c.own_load().and_then(|id| c.items.get(&id)))
            .is_some_and(|look| look.drag_engages && look.edge.is_none());
        if aims && self.try_enter_bench(camera) {
            return;
        }
        let on = self.aimed_now(camera);
        if !self.carrying() && on.is_some_and(|t| self.is_bench(&t)) {
            let note = "The bench stays: aim at something on it".to_string();
            self.session.connection.noted = Some((note, std::time::Instant::now()));
            return;
        }
        self.grab_or_drop(camera);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_math::glam::DQuat;

    #[test]
    fn a_look_through_a_frames_gap_is_in_its_outline_and_one_past_it_is_not() {
        let bar = |at: DVec3, half: DVec3| Part {
            mass: 1.0,
            twist: 0.0,
            at,
            half,
            turn: DQuat::IDENTITY,
            colour: [0; 3],
        };
        // Two bars 30 cm apart and nothing between them.
        let frame = [
            bar(DVec3::new(0.0, 0.0, 0.15), DVec3::new(0.3, 0.01, 0.01)),
            bar(DVec3::new(0.0, 0.0, -0.15), DVec3::new(0.3, 0.01, 0.01)),
        ];
        let outline = outline(&frame).expect("has pieces");
        let down = |x: f64, z: f64| met(DVec3::new(x, 1.0, z), DVec3::NEG_Y, outline);
        let through = down(0.0, 0.0).expect("in it");
        assert!((through - 0.99).abs() < 1e-12);
        assert!(down(0.4, 0.0).is_none());
        assert!(down(0.0, 0.2).is_none());
    }
}
