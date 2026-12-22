//! Where a held part comes to rest when put down at what the player aims at (ADR-0036, amended
//! 2026-12-21): on the floor under the point aimed at, or, aimed at a wall, at the foot of the
//! wall against it, on the flat of it nearest to down as it is held, as a person sets a stone
//! down on a flat side and not on a corner (2026-12-22: let go on a corner a lump tipped and
//! rolled up to 12 cm). The hands bring the real part there and let it go a hair above.

use super::Connection;
use super::place::support;
use creeer_math::glam::{DQuat, DVec3};
use creeer_physics::world::hull::Hull;
use creeer_sim::reach;

/// How far above the floor the hands let it go (m): never pressed onto it, which stored a
/// spring that shoved it later (ADR-0036, 2026-10-30).
const ABOVE: f64 = 0.008;
/// How far off a wall it is set (m).
const OFF_WALL: f64 = 0.004;
/// A surface whose normal leans up less than this is a wall.
const FLOOR_UP: f64 = 0.5;
/// How far apart the three rays that find a surface's normal are, sideways per metre.
const SPREAD: f64 = 0.004;
/// How far down from a wall's point its floor is looked for (m).
const DOWN: f64 = 2.5;

/// A thing reaching no farther than this (m) is turned in the hands onto its flat side from
/// however it is held, within [`TURNED`] (rad: 60°); a longer one, leant or stood by the player,
/// only squared up within [`SQUARED`] (10°).
const COMPACT: f64 = 0.15;
const TURNED: f64 = 1.05;
const SQUARED: f64 = 0.17;
/// A side it rests on firmly: its middle this share of its reach inside the side's edges.
const FIRM: f64 = 0.15;

/// The flat sides a part can rest on: each side's outward normal (its frame) and whether it
/// rests firmly there; and how far it reaches (m).
#[derive(Clone, Debug, Default)]
pub struct Rests {
    sides: Vec<(DVec3, bool)>,
    reach: f64,
}

impl Rests {
    /// The sides of the hull about `corners` that its middle lies over.
    pub(crate) fn of(corners: &[DVec3]) -> Self {
        let Ok((hull, _)) = Hull::new(corners) else {
            return Self::default();
        };
        let reach = hull.bounding_radius();
        let sides = (hull.faces().iter().enumerate())
            .filter_map(|(f, face)| {
                // The middle (the hull's origin) along the normal, inside each edge of the side.
                let ring: Vec<DVec3> = hull.ring(f).collect();
                let inside = (0..ring.len())
                    .filter_map(|k| {
                        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                        let edge = (b - a).try_normalize()?;
                        Some((-a).dot(face.normal.cross(edge)))
                    })
                    .fold(f64::MAX, f64::min);
                (inside > 0.0).then_some((face.normal, inside > FIRM * reach))
            })
            .collect();
        Self { sides, reach }
    }

    /// `turn` turned on the least that sets the part flat on a floor of normal `floor`: onto a
    /// side it rests on firmly if one is near enough, else any; as it is if none is.
    pub(crate) fn flat(&self, turn: DQuat, floor: DVec3) -> DQuat {
        let most = if self.reach <= COMPACT {
            TURNED
        } else {
            SQUARED
        };
        let nearest = |firm: bool| {
            (self.sides.iter())
                .filter(|(_, f)| *f || !firm)
                .map(|(n, _)| turn * *n)
                .map(|n| (n, n.angle_between(-floor)))
                .filter(|(_, off)| *off <= most)
                .min_by(|a, b| a.1.total_cmp(&b.1))
        };
        match nearest(true).or_else(|| nearest(false)) {
            Some((n, _)) => (DQuat::from_rotation_arc(n, -floor) * turn).normalize(),
            None => turn,
        }
    }
}

impl Connection {
    /// The flat sides of what the hands hold (worked out once a putting-down).
    pub fn resting_sides(&self) -> Rests {
        (self.own_load().and_then(|l| self.corners(l)))
            .map_or_else(Rests::default, |c| Rests::of(&c))
    }

    /// The centre at which what the hands hold, held at `turn`, rests on its `sides`, and how it
    /// is turned there, where the ray from `eye`
    /// along `way` meets the world within the hands' reach; none if it meets nothing there.
    pub fn resting_spot(
        &self,
        eye: DVec3,
        way: DVec3,
        turn: DQuat,
        sides: &Rests,
    ) -> Option<(DVec3, DQuat)> {
        let load = self.own_load()?;
        let centre = self.avatar()?.position;
        let up = centre.normalize();
        let corners = self.corners(load)?;
        let meets =
            |from: DVec3, way: DVec3, far: f64| self.aim_skipping(from, way, far, Some(load));
        let at = meets(eye, way, reach::REACH * 2.0)?;
        if !reach::within(centre, up, at.point) {
            return None;
        }
        let normal = self.normal_there(eye, way, at.point, load).unwrap_or(up);
        if normal.dot(up) >= FLOOR_UP {
            let turn = sides.flat(turn, normal);
            let below = support(&corners, turn, -normal) + ABOVE;
            return Some((at.point + normal * below, turn));
        }
        let turn = sides.flat(turn, up);
        let below = support(&corners, turn, -up) + ABOVE;
        // Against the wall: off it by the part's own depth, on the floor at its foot.
        let out = normal.reject_from(up).normalize_or(-way);
        let off = at.point + out * (support(&corners, turn, -out) + OFF_WALL);
        let floor = meets(off, -up, DOWN).map_or(off, |f| f.point);
        Some((floor + up * below, turn))
    }

    /// The outward normal of the surface met at `point` by the ray from `eye` along `way`,
    /// from two rays beside it that meet the same surface (none: an edge, or too far aslant).
    fn normal_there(
        &self,
        eye: DVec3,
        way: DVec3,
        point: DVec3,
        load: creeer_net::entity::EntityId,
    ) -> Option<DVec3> {
        let far = (point - eye).length();
        let side = way.any_orthonormal_vector();
        let beside = |s: DVec3| {
            let p = self
                .aim_skipping(eye, (way + s * SPREAD).normalize(), 2.0 * far, Some(load))?
                .point;
            ((p - point).length() < 0.1).then_some(p - point)
        };
        let n = beside(side)?
            .cross(beside(way.cross(side))?)
            .try_normalize()?;
        Some(if n.dot(way) > 0.0 { -n } else { n })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A brick held 40 degrees over is set on its flat; a post leant 25 degrees is left leaning,
    /// one 5 degrees off upright is stood square.
    #[test]
    fn a_thing_is_set_down_on_its_flat_and_a_leant_post_left_leaning() {
        let block = |h: DVec3| {
            let c: Vec<DVec3> = (0..8)
                .map(|k| {
                    let s = |b: u32| if k & b == 0 { -1.0 } else { 1.0 };
                    h * DVec3::new(s(1), s(2), s(4))
                })
                .collect();
            Rests::of(&c)
        };
        let over = |deg: f64| DQuat::from_rotation_z(deg.to_radians());
        let brick = block(DVec3::new(0.1, 0.03, 0.05));
        let set = brick.flat(over(40.0), DVec3::Y);
        assert!((set * DVec3::Y).dot(DVec3::Y) > 1.0 - 1e-9, "flat: {set}");
        let post = block(DVec3::new(0.05, 0.8, 0.05));
        let leant = over(25.0);
        assert_eq!(post.flat(leant, DVec3::Y), leant);
        let stood = post.flat(over(5.0), DVec3::Y);
        assert!(
            (stood * DVec3::Y).dot(DVec3::Y) > 1.0 - 1e-9,
            "square: {stood}"
        );
    }
}
