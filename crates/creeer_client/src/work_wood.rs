//! The wood under a blade (`work_view.rs`): where it lies on it, how deep it has gone, and the
//! line it will cut.

use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_render::DebugLines;
use creeer_server::Connection;

/// Over and under the blade its wood is looked for (m).
const LOOKED: f64 = 0.25;
/// Places along the blade the wood under it is felt at, each side of its middle.
const FELT: i32 = 12;
/// Solids farther than this from the blade are not under it (m, beyond their own size).
const NEAR: f64 = 0.8;
/// The cut line: its dashes and their gaps (m), how far off the wood it is drawn (m), and its
/// colour.
const DASH: f64 = 0.006;
const OFF: f64 = 0.0006;
const COLOUR: [f32; 4] = [1.0, 0.03, 0.01, 1.0];
/// Drawn as this many lines side by side, this far apart (m), to be seen from the eyes.
const THICK: i32 = 2;
const APART: f64 = 0.0004;

/// Where a blade lies: on `body` at `on`, pressed `into` it, running `along` (the world).
#[derive(Clone, Copy, Debug)]
pub struct Lie {
    pub body: EntityId,
    pub on: DVec3,
    pub into: DVec3,
    pub along: DVec3,
    /// The body's pose and its solid's revision when last seen.
    was: Option<(DVec3, DQuat, u32)>,
}

/// The first solid met from `from` going `way`: which, where, and its surface's normal.
fn cast(c: &Connection, from: DVec3, way: DVec3, far: f64) -> Option<(EntityId, DVec3, DVec3)> {
    let poses = c.poses_shared();
    (c.solids.iter())
        .filter_map(|(id, solid)| {
            let pose = poses.get(id)?;
            let (lo, hi) = solid.bounds()?;
            let size = lo.abs().max(hi.abs()).length();
            if (pose.position - from).length() > size + NEAR {
                return None;
            }
            let own = pose.orientation.inverse();
            let hit = solid.raycast(own * (from - pose.position), own * way, far)?;
            let normal = pose.orientation * hit.normal;
            Some((hit.distance, (*id, from + way * hit.distance, normal)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, hit)| hit)
}

/// The wood a point pressed `into` it at `at` rests on.
pub fn hit_from_above(c: &Connection, at: DVec3, into: DVec3) -> Option<(EntityId, DVec3, DVec3)> {
    cast(c, at - into * LOOKED, into, 2.0 * LOOKED)
}

/// A blade laid on `body` at `point` by someone looking `way`: flat on its surface, along
/// whichever of the wood's own ways goes most nearly from them, as a hand feels its edge.
pub fn laid_on(c: &Connection, body: EntityId, point: DVec3, way: DVec3) -> Option<Lie> {
    c.solids.get(&body)?;
    let (_, on, normal) = cast(c, point - way * 0.02, way, 0.05).filter(|(id, ..)| *id == body)?;
    let facing = way.reject_from(normal).try_normalize()?;
    let turn = c.poses_shared().get(&body)?.orientation;
    let along = [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .filter_map(|axis| (turn * axis).reject_from(normal).try_normalize())
        .map(|a| if a.dot(facing) < 0.0 { -a } else { a })
        .max_by(|a, b| a.dot(facing).total_cmp(&b.dot(facing)))?;
    Some(Lie {
        body,
        on,
        into: -normal,
        along,
        was: None,
    })
}

impl Lie {
    /// Goes with its wood where that has moved since last seen. (A cut gives it a new middle:
    /// then the blade stays where it is.)
    pub fn follow(&mut self, c: &Connection) {
        let (Some(solid), Some(pose)) =
            (c.solids.get(&self.body), c.poses().get(&self.body).copied())
        else {
            self.was = None;
            return;
        };
        let revision = solid.revision;
        if let Some((at, turned, seen)) = self.was
            && seen == revision
        {
            let turn = pose.orientation * turned.inverse();
            self.on = pose.position + turn * (self.on - at);
            (self.into, self.along) = (turn * self.into, turn * self.along);
        }
        self.was = Some((pose.position, pose.orientation, revision));
    }

    /// The highest wood under a blade `length` long lying so: whose, and how deep below where it
    /// was laid.
    pub fn under(&self, c: &Connection, length: f64) -> Option<(EntityId, f64)> {
        (-FELT..=FELT)
            .filter_map(|k| {
                let at = self.on + self.along * (0.5 * length * f64::from(k) / f64::from(FELT));
                let (id, p, _) = hit_from_above(c, at, self.into)?;
                Some((id, (p - self.on).dot(self.into)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

fn draw(lines: &mut DebugLines, a: DVec3, b: DVec3, lie: &Lie) {
    let aside = lie.along.cross(lie.into) * APART;
    for k in -THICK..=THICK {
        lines.line(a + aside * f64::from(k), b + aside * f64::from(k), COLOUR);
    }
}

/// The dashed line a blade `length` long lying so will cut: over the wood, and down its near and
/// far faces.
pub fn line(lines: &mut DebugLines, c: &Connection, lie: &Lie, length: f64) {
    #[allow(clippy::cast_possible_truncation)] // some hundred dashes
    let many = (0.5 * length / DASH) as i32;
    let at = |k: i32| {
        let from = lie.on + lie.along * (DASH * f64::from(k));
        hit_from_above(c, from, lie.into)
            .filter(|(id, ..)| *id == lie.body)
            .map(|(_, p, n)| p + n * OFF)
    };
    let mut ends: Option<[DVec3; 2]> = None;
    for k in -many..many {
        let (a, b) = (at(k), at(k + 1));
        if let (Some(a), Some(b)) = (a, b) {
            if k.rem_euclid(2) == 0 {
                draw(lines, a, b, lie);
            }
            ends = Some(ends.map_or([a, b], |[first, _]| [first, b]));
        }
    }
    let Some([near, far]) = ends else {
        return;
    };
    for (end, out) in [(near, -lie.along), (far, lie.along)] {
        for k in (0..64).step_by(2) {
            let down = |k: i32| {
                let from = end + lie.into * (OFF + DASH * f64::from(k)) + out * 0.05;
                cast(c, from, -out, 0.08)
                    .filter(|(id, ..)| *id == lie.body)
                    .map(|(_, p, n)| p + n * OFF)
            };
            let (Some(a), Some(b)) = (down(k), down(k + 1)) else {
                break;
            };
            draw(lines, a, b, lie);
        }
    }
}
