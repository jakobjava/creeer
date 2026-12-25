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
/// A surface whose normal leans up less than this is a wall (steeper than 72°: nothing laid
/// against it presses on it to speak of). At 0.5 a sawmill's 60° bed was one, and the timber laid
/// on it went to the ground at its foot (2026-12-23).
const FLOOR_UP: f64 = 0.3;
/// How far apart the three rays that find a surface's normal are, sideways per metre.
const SPREAD: f64 = 0.004;
/// Normals farther apart than this (rad) are two surfaces', met at an edge.
const EDGE: f64 = 0.2;
/// How far before the eyes a thing being put down comes from (m), and how far apart the points
/// of its underside are that may meet something on the way (m): closer than a bench's boards
/// are wide; and for the last [`LOW`] of it, closer than a tool's handle lying there is thick
/// (the saw set down in the knife's handle, 27 mm, was shot off the bench).
const NEAR: f64 = 0.25;
const APART: f64 = 0.06;
const LOW: f64 = 0.06;
const CLOSE: f64 = 0.025;
/// Carried, it is held so far over what is under it, and so much higher for that at most (m).
const OVER: f64 = 0.03;
const HIGHER: f64 = 0.25;
/// At most so many of them along it; and sides whose normals are nearer than this (their cosine:
/// 60°) are alike to a hand laying it down.
const MOST: f64 = 40.0;
const ALIKE: f64 = 0.5;
/// How far down from a wall's point its floor is looked for (m).
const DOWN: f64 = 2.5;

/// A thing reaching no farther than this (m) is turned in the hands onto its flat side from
/// however it is held, within [`TURNED`] (rad: 60°). A longer one as it came to hand is laid
/// along, never stood on its end; leant or stood by the player, only squared up within
/// [`SQUARED`] (10°).
const COMPACT: f64 = 0.15;
const TURNED: f64 = 1.05;
const SQUARED: f64 = 0.17;
/// A side it rests on firmly: its middle this share of its reach inside the side's edges.
const FIRM: f64 = 0.15;
/// An end of a long thing: a side farther off its middle than this share of its reach; or than this
/// share, and so many times as far as its nearest side. (A knife's handle is the heavy end: it was
/// stood on its butt; 2026-12-25.)
const END: f64 = 0.75;
const STANDS: (f64, f64) = (0.4, 2.5);

/// The flat sides a part can rest on: each side's outward normal (its frame), whether it rests
/// firmly there and whether it is an end; how far it reaches (m); and the planes of all its sides
/// (outward normal, distance from its middle (m)).
#[derive(Clone, Debug, Default)]
pub struct Rests {
    sides: Vec<(DVec3, bool, bool)>,
    reach: f64,
    planes: Vec<(DVec3, f64)>,
}

impl Rests {
    /// The sides of the hull about `corners` that its middle lies over.
    pub(crate) fn of(corners: &[DVec3]) -> Self {
        let Ok((hull, _)) = Hull::new(corners) else {
            return Self::default();
        };
        let reach = hull.bounding_radius();
        let planes: Vec<(DVec3, f64)> = (hull.faces().iter().enumerate())
            .filter_map(|(f, face)| Some((face.normal, hull.ring(f).next()?.dot(face.normal))))
            .collect();
        let least = planes.iter().fold(f64::MAX, |a, p| a.min(p.1));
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
                let far = ring[0].dot(face.normal);
                let end = far > END * reach || (far > STANDS.0 * reach && far > STANDS.1 * least);
                (inside > 0.0).then_some((face.normal, inside > FIRM * reach, end))
            })
            .collect();
        Self {
            sides,
            reach,
            planes,
        }
    }

    /// The ways it can lie on a floor of normal `floor` from `turn`: on each side it rests on
    /// firmly but its ends (any but the ends, if none is firm), sides nearly alike once.
    pub fn lying(&self, turn: DQuat, floor: DVec3) -> Vec<DQuat> {
        let mut kept: Vec<DVec3> = Vec::new();
        for firm in [true, false] {
            if !kept.is_empty() {
                break;
            }
            for (n, f, end) in &self.sides {
                if (*f || !firm) && !end && kept.iter().all(|k| k.dot(*n) < ALIKE) {
                    kept.push(*n);
                }
            }
        }
        (kept.iter())
            .map(|n| (DQuat::from_rotation_arc(turn * *n, -floor) * turn).normalize())
            .collect()
    }

    /// How far under its middle it reaches (m), turned `turn`.
    pub fn hangs(&self, turn: DQuat, up: DVec3) -> f64 {
        (self.underside(turn, up, CLOSE).iter()).fold(0.0, |low, p| f64::max(low, -p.dot(up)))
    }

    /// Points on its underside, turned `turn`, off its middle, `apart` or a little farther
    /// (m; at most [`MOST`] along it).
    fn underside(&self, turn: DQuat, up: DVec3, apart: f64) -> Vec<DVec3> {
        let planes: Vec<(DVec3, f64)> = self.planes.iter().map(|(n, d)| (turn * *n, *d)).collect();
        let apart = apart.max(2.0 * self.reach / MOST);
        // Along the level way its long side goes, as near as its planes tell, and across.
        let along = (planes.iter())
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n.cross(up))
            .filter(|a| a.length_squared() > 0.25)
            .map_or_else(|| up.any_orthonormal_vector(), DVec3::normalize);
        let across = up.cross(along);
        #[allow(clippy::cast_possible_truncation)] // at most half of MOST
        let steps = (self.reach / apart).ceil() as i32;
        let mut out = Vec::new();
        for i in -steps..=steps {
            for k in -steps..=steps {
                let level = (along * f64::from(i) + across * f64::from(k)) * apart;
                // The plumb line there runs inside it from its lowest to its highest.
                let (mut low, mut high) = (-self.reach, self.reach);
                for (n, d) in &planes {
                    let (lean, room) = (n.dot(up), d - n.dot(level));
                    if lean < -1e-9 {
                        low = low.max(room / lean);
                    } else if lean > 1e-9 {
                        high = high.min(room / lean);
                    } else if room < 0.0 {
                        low = f64::MAX;
                    }
                }
                if low <= high {
                    out.push(level + up * low);
                }
            }
        }
        out
    }

    /// `turn` turned on the least that sets the part flat on a floor of normal `floor`: onto a
    /// side it rests on firmly if one is near enough, else any; as it is if none is. `meant`:
    /// the player turned it so.
    pub(crate) fn flat(&self, turn: DQuat, floor: DVec3, meant: bool) -> DQuat {
        let compact = self.reach <= COMPACT;
        let laid = !compact && !meant;
        let most = if compact || laid { TURNED } else { SQUARED };
        let nearest = |firm: bool, most: f64| {
            (self.sides.iter())
                .filter(|(_, f, end)| (*f || !firm) && !(laid && *end))
                .map(|(n, ..)| turn * *n)
                .map(|n| (n, n.angle_between(-floor)))
                .filter(|(_, off)| *off <= most)
                .min_by(|a, b| a.1.total_cmp(&b.1))
        };
        // (Pointed straight at a steep bed, a timber is a quarter turn from lying on it.)
        let any = if laid { std::f64::consts::PI } else { most };
        match nearest(true, most).or_else(|| nearest(false, any)) {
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

    /// The centre at which what the hands hold, held at `turn` (`meant`: turned so by the
    /// player), rests on its `sides`, and how it
    /// is turned there, where the ray from `eye`
    /// along `way` meets the world within the hands' reach; none if it meets nothing there.
    pub fn resting_spot(
        &self,
        eye: DVec3,
        way: DVec3,
        (turn, meant): (DQuat, bool),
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
        // (A gap it does not fit into, between a bench's boards say, is no wall it lies at the foot
        // of: it lies over it. A board was laid 28 cm beside where it was aimed; 2026-12-25.)
        let fits = || {
            let out = normal.reject_from(up).normalize_or(-way);
            let turn = sides.flat(turn, up, meant);
            let deep = support(&corners, turn, -out) + support(&corners, turn, out);
            meets(at.point + out * OFF_WALL, out, deep).is_none()
        };
        let floor = normal.dot(up) >= FLOOR_UP;
        if floor || !fits() {
            let normal = if floor { normal } else { up };
            let turn = sides.flat(turn, normal, meant);
            let below = support(&corners, turn, -normal) + ABOVE;
            let to = at.point + normal * below;
            return Some((self.lies_over(eye, way, (to, turn), sides, load), turn));
        }
        let turn = sides.flat(turn, up, meant);
        let below = support(&corners, turn, -up) + ABOVE;
        // Against the wall: off it by the part's own depth, on the floor at its foot.
        let out = normal.reject_from(up).normalize_or(-way);
        let off = at.point + out * (support(&corners, turn, -out) + OFF_WALL);
        let floor = meets(off, -up, DOWN).map_or(off, |f| f.point);
        Some((floor + up * below, turn))
    }

    /// How far higher than at `offset` from the player, turned `turn`, what the hands hold of such
    /// `sides` has to be to be clear of all that is under it (m; [`HIGHER`] at most).
    pub fn clears(&self, (offset, turn): (DVec3, DQuat), sides: &Rests) -> f64 {
        let (Some(load), Some(me)) = (self.own_load(), self.avatar()) else {
            return 0.0;
        };
        let up = me.position.normalize();
        let at = me.position + offset;
        (sides.underside(turn, up, APART).iter())
            .filter_map(|p| {
                let from = at + *p + up * HIGHER;
                let hit = self.aim_skipping(from, -up, HIGHER + OVER, Some(load))?;
                Some(HIGHER + OVER - (from - hit.point).dot(up))
            })
            .fold(0.0, f64::max)
            .min(HIGHER)
    }

    /// Where it stops, brought along `way` from `eye` to `to` turned `turn`: on whatever is under
    /// any of it, not only under the point aimed at. (Aimed at a gap between a bench's boards, a
    /// saw was pressed 20 cm down through them till the bench broke; 2026-12-24.)
    fn lies_over(
        &self,
        eye: DVec3,
        way: DVec3,
        (to, turn): (DVec3, DQuat),
        sides: &Rests,
        load: creeer_net::entity::EntityId,
    ) -> DVec3 {
        let far = (to - eye).dot(way) - NEAR;
        if far <= 0.0 {
            return to;
        }
        let up = to.normalize();
        let under = [APART, CLOSE].map(|apart| sides.underside(turn, up, apart));
        // How far the nearest of its points goes along a way before it meets something.
        let goes = |fine: usize, back: DVec3, along: DVec3, most: f64| {
            (under[fine].iter())
                .filter_map(|p| {
                    let from = back + *p;
                    let hit = self.aim_skipping(from, along, most, Some(load))?;
                    Some((hit.point - from).dot(along))
                })
                .fold(most, f64::min)
        };
        let short = far - goes(0, to - way * far, way, far);
        let stopped = to - way * if short < ABOVE { 0.0 } else { short };
        // Then straight down on what lies there, from over it.
        let most = LOW + (stopped - to).dot(up).max(0.0) + ABOVE;
        let from = stopped + up * LOW;
        from - up * (goes(1, from, -up, most) - ABOVE)
    }

    /// The outward normal of the surface met at `point` by the ray from `eye` along `way`,
    /// from two rays beside it that meet the same surface (none: an edge, or too far aslant). At
    /// an edge, where the rays to its other sides tell otherwise, straight up if either surface
    /// there is a floor: rays that meet both tell of a slope that is not there. (A thing aimed at the rim of a bench's board was stood aslant 20 cm over it.)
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
        let of = |a: f64, b: f64| {
            let n = beside(side * a)?
                .cross(beside(way.cross(side) * b)?)
                .try_normalize()?;
            Some(if n.dot(way) > 0.0 { -n } else { n })
        };
        let (n, other) = (of(1.0, 1.0), of(-1.0, -1.0));
        if let (Some(n), Some(other)) = (n, other)
            && n.angle_between(other) < EDGE
        {
            return Some(n);
        }
        let up = point.normalize();
        let mut met = [n, other, of(1.0, -1.0), of(-1.0, 1.0)]
            .into_iter()
            .flatten();
        let rim = met.clone().any(|n| n.dot(up) >= FLOOR_UP);
        if rim { Some(up) } else { met.next() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A knife lies, however it is turned: its heavy handle's butt is no side to lie on.
    #[test]
    fn a_thing_heavy_at_one_end_is_not_stood_on_it() {
        let corners: Vec<DVec3> = [(-0.05, 0.014), (0.06, 0.012), (0.17, 0.002)]
            .iter()
            .flat_map(|(x, r)| {
                (0..8).map(move |k| {
                    let a = std::f64::consts::TAU * f64::from(k) / 8.0;
                    let round = DVec3::new(0.0, creeer_math::det::cos(a), creeer_math::det::sin(a));
                    DVec3::X * *x + round * *r
                })
            })
            .collect();
        let ways = Rests::of(&corners).lying(DQuat::IDENTITY, DVec3::Y);
        assert!(!ways.is_empty());
        for turn in ways {
            assert!(Rests::of(&corners).hangs(turn, DVec3::Y) < 0.03);
            let along = (turn * DVec3::X).y;
            assert!(along.abs() < 0.2, "stands: {along}");
        }
    }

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
        let set = brick.flat(over(40.0), DVec3::Y, true);
        assert!((set * DVec3::Y).dot(DVec3::Y) > 1.0 - 1e-9, "flat: {set}");
        let post = block(DVec3::new(0.05, 0.8, 0.05));
        let leant = over(25.0);
        assert_eq!(post.flat(leant, DVec3::Y, true), leant);
        let stood = post.flat(over(5.0), DVec3::Y, true);
        assert!(
            (stood * DVec3::Y).dot(DVec3::Y) > 1.0 - 1e-9,
            "square: {stood}"
        );
        // As it came to hand it is laid along whatever is aimed at: level, or a bed of 60°.
        let slope = DVec3::new(-creeer_math::det::sin(60f64.to_radians()), 0.5, 0.0);
        for (held, floor) in [
            (over(60.0), DVec3::Y),
            (over(75.0), slope),
            (over(90.0), slope),
            (over(90.0), -slope.reflect(DVec3::Y)),
        ] {
            let along = (post.flat(held, floor, false) * DVec3::Y).dot(floor);
            assert!(along.abs() < 1e-9, "flat along {floor}: {along}");
        }
    }
}
