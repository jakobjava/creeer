//! The wood under a blade (`work_view.rs`): where it lies on it, how deep it has gone, and the
//! line it will cut.

use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_render::DebugLines;
use creeer_server::Connection;

/// Over and under the blade its wood is looked for (m).
const LOOKED: f64 = 0.25;
/// But a file's on a gap's side only from its own back: behind it is the gap's other side (m); a
/// side it is where the way in is farther than 15 degrees from straight down (its cosine).
const BACK: f64 = 8.0e-3;
const LEVEL_IN: f64 = 0.966;
/// Places along the blade the wood under it is felt at, each side of its middle.
const FELT: i32 = 20;
/// Solids farther than this from the blade are not under it (m, beyond their own size).
const NEAR: f64 = 0.8;
/// The cut line: its dashes and their gaps (m), how far off the wood it is drawn (m), and its
/// colour.
const DASH: f64 = 0.006;
/// So many of them down a face at most.
const DOWN: f64 = 64.0;
const OFF: f64 = 0.0006;
const COLOUR: [f32; 4] = [1.0, 0.03, 0.01, 1.0];
/// Drawn as this many lines side by side, this far apart (m), to be seen from the eyes.
const THICK: i32 = 2;
const APART: f64 = 0.0004;
/// How far past the wood's edges a hand may take an edge or a point (m).
const PAST: f64 = 0.03;
/// A face within 11 degrees of how a blade lies is the one it lies on, if nothing covers it (m).
const FLAT: f64 = 0.98;
const OVER_IT: f64 = 0.4e-3;
/// How finely a pushed edge feels for the wood (m), and how many dashes ahead of it are drawn.
const STEP: f64 = 0.001;
const AHEAD: i32 = 8;
/// Other wood no farther below the highest than this is cut as soon, and has the line too (m).
const LEVEL: f64 = 0.003;
/// A face that runs along with the blade's way in as nearly as this (the sine: 6 degrees) is a side
/// of the wood, not its top. (Stood a little crooked, a side was met 8 cm below its edge from just
/// before that, and the line down it began there; the user, 2026-12-26.)
const SIDE: f64 = 0.1;

/// Where a blade lies: on `body` at `on`, pressed `into` it, running `along` (the world).
#[derive(Clone, Copy, Debug)]
pub struct Lie {
    pub body: EntityId,
    pub on: DVec3,
    pub into: DVec3,
    pub along: DVec3,
    /// How far behind it its wood is looked for (m).
    pub(super) behind: f64,
    /// The body's pose and its solid's revision when last seen.
    pub(super) was: Option<(DVec3, DQuat, u32)>,
}

/// Places along a file and across it the wood under it is felt at, each side of its middle.
const FELT_FILE: (i32, i32) = (12, 2);

/// The first solid met from `from` going `way`: which, where, and its surface's normal.
pub(super) fn cast(
    c: &Connection,
    from: DVec3,
    way: DVec3,
    far: f64,
) -> Option<(EntityId, DVec3, DVec3)> {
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

/// The way over a face that is on from someone looking `way` with `up` over them: away from
/// them, or up a face that stands upright.
pub fn facing(normal: DVec3, (way, up): (DVec3, DVec3)) -> Option<DVec3> {
    let on = if normal.dot(up).abs() < 0.5 { up } else { way };
    on.reject_from(normal).try_normalize()
}

/// A way of the wood so many times as far as across it is its length, and a saw is laid along that
/// only for someone who looks along it within 15 degrees (its tangent). (Clicked from the bench's
/// other end, before they stepped up to it, it lay along a board and rubbed 40 cm of it.)
const LONG: f64 = 1.5;
const LENGTHWISE: f64 = 0.27;

/// A blade laid on `body` at `point` by someone looking `way` with `up` over them: flat on its
/// surface, along whichever of the wood's own ways goes most nearly from them, as a hand feels
/// its edge, across a long one; a `pushed` one across the face's narrow way, its handle toward them.
pub fn laid_on(
    c: &Connection,
    body: EntityId,
    point: DVec3,
    (way, up): (DVec3, DVec3),
    pushed: bool,
) -> Option<Lie> {
    let (lo, hi) = c.solids.get(&body)?.bounds()?;
    let (_, on, normal) = cast(c, point - way * 0.02, way, 0.05).filter(|(id, ..)| *id == body)?;
    let facing = facing(normal, (way, up))?;
    let turn = c.poses_shared().get(&body)?.orientation;
    let ways = [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .filter_map(|axis| Some(((turn * axis).reject_from(normal).try_normalize()?, axis)))
        .map(|(a, axis)| (if a.dot(facing) < 0.0 { -a } else { a }, axis));
    let size = hi - lo;
    let flat = |axis: DVec3| (turn * axis).dot(normal).abs() < 0.5;
    let narrow = (ways.clone().filter(|w| flat(w.1))).fold(f64::MAX, |n, w| n.min(size.dot(w.1)));
    let along = if pushed {
        let (along, _) = ways
            .filter(|(_, axis)| flat(*axis))
            .min_by(|a, b| size.dot(a.1).total_cmp(&size.dot(b.1)))?;
        // The handle toward the hand: this side of a face lain flat, below an upright one, else to
        // the right.
        let hand = facing - facing.cross(normal) * 0.1;
        if along.dot(hand) < 0.0 { -along } else { along }
    } else {
        let fits = |(a, axis): &(DVec3, DVec3)| {
            a.dot(facing)
                * if size.dot(*axis) > LONG * narrow {
                    LENGTHWISE
                } else {
                    1.0
                }
        };
        ways.max_by(|a, b| fits(a).total_cmp(&fits(b)))?.0
    };
    Some(Lie {
        body,
        on,
        into: -normal,
        along,
        behind: LOOKED,
        was: None,
    })
}

impl Lie {
    /// A file's: its wood is looked for from its back, if it lies on a side.
    pub(super) fn felt_near(mut self) -> Self {
        let side = self.into.dot(self.on.normalize_or_zero()) > -LEVEL_IN;
        self.behind = if side { BACK } else { LOOKED };
        self
    }

    /// Its wood is looked for from as far behind it as nothing is.
    pub(super) fn felt_free(mut self, c: &Connection) -> Self {
        let from = self.on - self.into * OVER_IT;
        let met = cast(c, from, -self.into, LOOKED);
        let free = met.map_or(LOOKED, |(_, p, _)| p.distance(from));
        self.behind = free.max(BACK);
        self
    }

    /// Whether it lies on a side.
    pub(super) fn on_a_side(&self) -> bool {
        self.behind < LOOKED
    }

    /// How far down its way in its own wood goes, from where it lies (m).
    fn foot(&self, c: &Connection) -> Option<f64> {
        let (lo, hi) = c.solids.get(&self.body)?.bounds()?;
        let pose = *c.poses_shared().get(&self.body)?;
        let into = pose.orientation.inverse() * self.into;
        let middle = pose.position + pose.orientation * (0.5 * (lo + hi));
        Some((middle - self.on).dot(self.into) + (0.5 * (hi - lo)).dot(into.abs()))
    }

    /// The wood it would rest on at `at`.
    pub(super) fn meets(&self, c: &Connection, at: DVec3) -> Option<(EntityId, DVec3, DVec3)> {
        cast(
            c,
            at - self.into * self.behind,
            self.into,
            self.behind + LOOKED,
        )
    }

    /// One made up.
    #[cfg(test)]
    pub fn at(on: DVec3, into: DVec3, along: DVec3) -> Self {
        Self {
            body: EntityId(0),
            on,
            into,
            along,
            behind: LOOKED,
            was: None,
        }
    }

    /// Goes with its wood where that has moved since last seen. (A cut gives it a new middle:
    /// then the blade stays where it is, unless it is `in_it`: what a bit takes moves that by a hair,
    /// and the wood may turn with it.)
    pub fn follow(&mut self, c: &Connection, in_it: bool) {
        let (Some(solid), Some(pose)) =
            (c.solids.get(&self.body), c.poses().get(&self.body).copied())
        else {
            self.was = None;
            return;
        };
        let revision = solid.revision;
        if let Some((at, turned, seen)) = self.was
            && (in_it || seen == revision)
        {
            let turn = pose.orientation * turned.inverse();
            self.on = pose.position + turn * (self.on - at);
            (self.into, self.along) = (turn * self.into, turn * self.along);
        }
        self.was = Some((pose.position, pose.orientation, revision));
    }

    /// Where a look from `from` going `way` meets its own wood, and the face's normal there.
    pub fn own(&self, c: &Connection, from: DVec3, way: DVec3, far: f64) -> Option<(DVec3, DVec3)> {
        let (solid, poses) = (c.solids.get(&self.body)?, c.poses_shared());
        let pose = poses.get(&self.body)?;
        let own = pose.orientation.inverse();
        let hit = solid.raycast(own * (from - pose.position), own * way, far)?;
        Some((from + way * hit.distance, pose.orientation * hit.normal))
    }

    /// It lies on `body` from now on.
    pub fn rests_on(&mut self, body: EntityId) {
        if self.body != body {
            (self.body, self.was) = (body, None);
        }
    }

    /// Its own wood's face at `at`, if it is there (not another face beside it).
    pub fn face(&self, c: &Connection, at: DVec3) -> Option<DVec3> {
        let (solid, pose) = (
            c.solids.get(&self.body)?,
            *c.poses_shared().get(&self.body)?,
        );
        let own = pose.orientation.inverse();
        let hit = solid.face_at(own * (at - pose.position), own * self.into, PAST)?;
        let p = at + self.into * (hit.point - own * (at - pose.position)).dot(own * self.into);
        // (Free from just over it: nothing else lies on it.)
        let (id, ..) = cast(c, p - self.into * OVER_IT, self.into, 2.0 * OVER_IT)?;
        ((pose.orientation * hit.normal).dot(self.into) < -FLAT && id == self.body).then_some(p)
    }

    /// Whether there is wood to work at `at` or close by it (`ways`: to the right, and away).
    pub fn near(&self, c: &Connection, at: DVec3, (right, away): (DVec3, DVec3)) -> bool {
        [DVec3::ZERO, right, -right, away, -away]
            .into_iter()
            .any(|w| self.has(c, at + w * PAST))
    }

    /// Whether there is wood to work at `at`.
    pub fn has(&self, c: &Connection, at: DVec3) -> bool {
        self.face(c, at).is_some()
    }

    /// The highest wood under a blade `length` long lying so, a file's `wide`: whose, and how deep
    /// below where it was laid.
    pub fn under(&self, c: &Connection, (length, wide): (f64, f64)) -> Option<(EntityId, f64)> {
        let (felt, rows) = if wide > 0.0 { FELT_FILE } else { (FELT, 0) };
        let aside = self.along.cross(self.into) * (0.4 * wide / f64::from(rows.max(1)));
        (-felt..=felt)
            .flat_map(|k| (-rows..=rows).map(move |r| (k, r)))
            .filter_map(|(k, r)| {
                let far = 0.5 * length * f64::from(k) / f64::from(felt);
                let at = self.on + self.along * far + aside * f64::from(r);
                let (id, p, _) = self.meets(c, at)?;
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

/// The rim of what will break, in the frame of `pose`: dashed, seen through the wood's skin from
/// all sides.
pub(super) fn ring(lines: &mut DebugLines, pose: &Frame64, rim: &[DVec3]) {
    #[allow(clippy::cast_precision_loss)] // a few corners
    let middle = rim.iter().sum::<DVec3>() / rim.len().max(1) as f64;
    for (a, b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
        let [a, b] = [a, b].map(|p| *p + (*p - middle).normalize_or_zero() * OFF);
        let far = (b - a).length();
        let mut at = 0.0;
        while at < far {
            let to = (at + DASH).min(far);
            let on = |s: f64| pose.position + pose.rotation * a.lerp(b, s / far);
            lines.line(on(at), on(to), COLOUR);
            at += 2.0 * DASH;
        }
    }
}

/// The `k`th dash of a line whose places on the wood are `at` (counted in dashes). An end over a cut
/// that crosses the line is at the cut's near side. (The dash was left out, and the line down a face
/// ended there; the user, 2026-12-29.)
fn dash(at: impl Fn(f64) -> Option<DVec3>, k: i32) -> Option<[DVec3; 2]> {
    let k = f64::from(k);
    let from = [0.0, 0.25, 0.5].into_iter().find_map(|s| at(k + s))?;
    let to = [1.0, 0.75, 0.5].into_iter().find_map(|s| at(k + s))?;
    Some([from, to])
}

/// The dashed line a blade `length` long lying so will cut: over the wood (over its `kerf`, if it
/// is in one), and down its near and far faces.
pub fn line(lines: &mut DebugLines, c: &Connection, lie: &Lie, length: f64, kerf: bool) {
    let deep = |p: DVec3| (p - lie.on).dot(lie.into);
    #[allow(clippy::cast_possible_truncation)] // some hundred dashes
    let many = (0.5 * length / DASH) as i32;
    let over = |k: f64| {
        let (_, p, n) = lie
            .meets(c, lie.on + lie.along * (DASH * k))
            .filter(|(id, p, _)| *id == lie.body || deep(*p).abs() < LEVEL)
            .filter(|(_, _, n)| n.dot(lie.into) < -SIDE)?;
        let up = if kerf { deep(p).max(0.0) } else { 0.0 };
        Some(p - lie.into * up + n * OFF)
    };
    let mut ends: Option<[DVec3; 2]> = None;
    for k in -many..many {
        if let Some([a, b]) = dash(over, k) {
            if k.rem_euclid(2) == 0 {
                draw(lines, a, b, lie);
            }
            ends = Some(ends.map_or([a, b], |[first, _]| [first, b]));
        }
    }
    let (Some([near, far]), Some(foot)) = (ends, lie.foot(c)) else {
        return;
    };
    for (end, out) in [(near, -lie.along), (far, lie.along)] {
        // (From a hair inside the wood itself: just on the edge a look passes by it, and so it did
        // for a cut leant 45 degrees, its line drawn off the wood. Through a kerf nothing is met.)
        let end = end + lie.into * (2.0 * OFF) + out * 0.05;
        let down = |k: f64| {
            cast(c, end + lie.into * (DASH * k), -out, 0.08)
                .filter(|(id, ..)| *id == lie.body)
                .map(|(_, p, n)| p + n * OFF)
        };
        #[allow(clippy::cast_possible_truncation)] // as many as are drawn
        let last = ((foot - deep(end)) / DASH).clamp(0.0, DOWN) as i32;
        for k in (0..=last).step_by(2) {
            if let Some([a, b]) = dash(down, k) {
                draw(lines, a, b, lie);
            }
        }
    }
}

/// Where a pushed edge `length` long lying so will go: the edge itself over the wood, and
/// dashes from it the `way` it takes its shaving.
pub fn band(lines: &mut DebugLines, c: &Connection, lie: &Lie, length: f64, way: DVec3) {
    let on = |p: DVec3| lie.face(c, p).map(|p| p - lie.into * OFF);
    #[allow(clippy::cast_possible_truncation)] // a hundred or so
    let many = (length / STEP) as i32;
    let edge: Vec<DVec3> = (0..=many)
        .filter_map(|k| on(lie.on + lie.along * (STEP * f64::from(k) - 0.5 * length)))
        .collect();
    let (Some(first), Some(last)) = (edge.first(), edge.last()) else {
        return;
    };
    draw(lines, *first, *last, lie);
    let across = Lie { along: way, ..*lie };
    for from in [*first, *last] {
        for k in (1..AHEAD).step_by(2) {
            let at = |k: i32| on(from + way * (DASH * f64::from(k)));
            let (Some(a), Some(b)) = (at(k), at(k + 1)) else {
                break;
            };
            draw(lines, a, b, &across);
        }
    }
}
