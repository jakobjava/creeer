//! Where a held part comes to rest when put down at what the player aims at (ADR-0036, amended
//! 2026-12-21): on the floor under the point aimed at, or, aimed at a wall, at the foot of the
//! wall against it. The hands bring the real part there and let it go a hair above; nothing is
//! snapped, turned or joined.

use super::Connection;
use super::place::support;
use creeer_math::glam::{DQuat, DVec3};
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

impl Connection {
    /// The centre at which what the hands hold, turned `turn`, rests where the ray from `eye`
    /// along `way` meets the world within the hands' reach; none if it meets nothing there.
    pub fn resting_spot(&self, eye: DVec3, way: DVec3, turn: DQuat) -> Option<DVec3> {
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
        let below = support(&corners, turn, -up) + ABOVE;
        if normal.dot(up) >= FLOOR_UP {
            return Some(at.point + up * below);
        }
        // Against the wall: off it by the part's own depth, on the floor at its foot.
        let out = normal.reject_from(up).normalize_or(-way);
        let off = at.point + out * (support(&corners, turn, -out) + OFF_WALL);
        let floor = meets(off, -up, DOWN).map_or(off, |f| f.point);
        Some(floor + up * below)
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
