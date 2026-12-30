//! What the hands hold, put between the jaws of a vice aimed at (ADR-0149): on its edge, its broad
//! side to the jaw. Its middle is along the jaw where the crosshair is, and level with the jaws' top
//! with that on the jaw's inner edge, higher farther away and lower nearer: how high it stands,
//! where, and how it is turned are the player's.

use super::{Connection, Kind};
use creeer_math::Frame64;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_net::message::Jaws;
use creeer_sim::reach;
use creeer_sim::solid::SolidBody;

/// Aimed so far behind the bench's edge at the most (m), it is meant: farther is the bench.
const BEHIND: f64 = 0.03;
/// And so far before the jaw (m): aimed at its face or its handles it is meant as well. (Aimed at
/// the jaw's front edge a piece was laid on it, and fell; 2026-12-26.)
const AT_IT: f64 = 0.12;
/// What is at a vice already is meant there still when aimed so much farther off it (m). (At the
/// very edge of it a board stood up and lay down again with every tremble of the crosshair.)
const STAYS: f64 = 0.03;
/// Aimed so far before the mouth's middle (m), by the jaw's edge, its middle is level with the jaws.
const LEVEL: f64 = 0.03;
/// What is met on the way to the mouth is the vice itself, no farther before it than this (m).
const BEFORE: f64 = 0.18;
/// At least so much of a piece goes in (m).
const DEEP: f64 = 0.045;
/// And at least so much of it stands over the jaws, for a hand to take it out again (m).
const SHOWS: f64 = 0.03;
/// Whether something is in the way of it there is felt at so many places to either side, over so
/// much of its height (m), so close to the jaw (m).
const FELT: i32 = 4;
const HIGH: f64 = 0.4;
const CLOSE: f64 = 0.003;
/// So far over that it is held (m).
const OVER: f64 = 0.03;

/// How a thing goes in a vice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InVice {
    /// Where the crosshair is on its mouth (the world).
    pub on: DVec3,
    /// Where its middle goes (the world), and how it is turned.
    pub spot: DVec3,
    pub turn: DQuat,
    /// The way out from the bench to the jaw, how deep its lowest is in there, and how far before
    /// it the jaw's front is (m).
    pub out: DVec3,
    pub deep: f64,
    pub front: f64,
}

impl Connection {
    /// How what the hands hold at `turn` goes in the vice that the way `aim` from the eyes comes
    /// to, if it is empty and it fits.
    pub fn in_vice(&self, aim: (DVec3, DVec3), turn: DQuat) -> Option<InVice> {
        let (v, taken) = self.at_vice(aim, turn)?;
        taken.is_none().then_some(v)
    }

    /// Whether it would go in a vice there, were nothing in its way: another piece in it, a saw
    /// laid across it.
    pub fn vice_taken(&self, aim: (DVec3, DVec3), turn: DQuat) -> bool {
        self.over_vice(aim, turn).is_some()
    }

    /// Where it is held over what is in its way there, turned as it would go in. (It went down to the
    /// ground under the open mouth, past the corner just sawn off that lay on the jaws, and up into
    /// the hands again: "sometimes it refuses to take it"; the user, 2026-12-29.)
    pub fn over_vice(&self, aim: (DVec3, DVec3), turn: DQuat) -> Option<(DVec3, DQuat)> {
        let (v, taken) = self.at_vice(aim, turn)?;
        let up = v.spot.normalize();
        Some((v.spot + up * (v.deep + taken? + OVER), v.turn))
    }

    /// How it goes in, and how high over the jaws what is in its way there stands, if anything is.
    fn at_vice(&self, aim: (DVec3, DVec3), turn: DQuat) -> Option<(InVice, Option<f64>)> {
        (self.items.iter())
            .filter_map(|(id, look)| Some((*id, look.jaws?)))
            .find_map(|(id, jaws)| self.between((id, &jaws), aim, turn))
    }

    /// The corners of `id` itself about its drawn frame, not its box's. (A wedge sawn off a blank
    /// and turned was reckoned to stand 4 cm higher than it did, and was out of the hand's reach.)
    fn outline(&self, id: EntityId) -> Option<Vec<DVec3>> {
        let whole = |s: &&SolidBody| s.cells().iter().any(|c| !c.vertices.is_empty());
        match (self.kinds.get(&id)?, self.solids.get(&id).filter(whole)) {
            (Kind::Solid(sol), Some(s)) if sol.pieces.is_empty() => {
                Some(s.cells().iter().flat_map(|c| c.vertices.clone()).collect())
            }
            _ => self.corners(id),
        }
    }

    fn between(
        &self,
        (id, jaws): (EntityId, &Jaws),
        (eye, way): (DVec3, DVec3),
        turn: DQuat,
    ) -> Option<(InVice, Option<f64>)> {
        let pose = *self.poses_shared().get(&id)?;
        let jaw = Frame64::new(pose.position, pose.orientation);
        let into = |z: f64| jaw * Frame64::from_position(DVec3::new(0.0, jaws.half.y, z));
        // (Open, its mouth is as deep as it opens; the middle of that.)
        let mouth = into(-jaws.half.z - 0.5 * jaws.opens);
        let own = mouth.inverse();
        let (from, goes) = (own.transform_point(eye), own.transform_vector(way));
        let far = -from.y / goes.y;
        if !(far > 0.0 && far < 2.0 * reach::REACH) {
            return None;
        }
        let at = from + goes * far;
        let jaw = 0.5 * jaws.opens + 2.0 * jaws.half.z;
        let stays = if self.at_vice { STAYS } else { 0.0 };
        let meant = -0.5 * jaws.opens - BEHIND - stays..=jaw + AT_IT + stays;
        if at.x.abs() > jaws.half.x + stays || !meant.contains(&at.z) {
            return None;
        }
        let me = self.avatar()?.position;
        let load = self.own_load()?;
        let on = mouth.transform_point(at);
        let met = self.aim_skipping(eye, way, far, Some(load));
        let before = met.is_some_and(|m| (m.point - eye).length() < far - BEFORE);
        if before || !reach::within(me, me.normalize(), on) {
            return None;
        }
        // Its thinnest way across the mouth: the side they see, held flat, to the jaw.
        let corners = self.outline(load)?;
        let lies = own.rotation * turn;
        let reaches = |n: DVec3| {
            let along = corners.iter().map(|c| c.dot(n));
            let (lo, hi) = along.fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(d), h.max(d)));
            hi - lo
        };
        let thin = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .min_by(|a, b| reaches(*a).total_cmp(&reaches(*b)))?;
        if reaches(thin) >= jaws.opens {
            return None;
        }
        let n = lies * thin;
        let n = if n.y + n.z < 0.0 { -n } else { n };
        let lies = (DQuat::from_rotation_arc(n, DVec3::Z) * lies).normalize();
        // Between the screws; over them, what is too wide for that.
        let (mut lo, mut hi) = (DVec3::MAX, DVec3::MIN);
        for c in &corners {
            (lo, hi) = (lo.min(lies * *c), hi.max(lies * *c));
        }
        let mut y = (LEVEL - at.z).min(-lo.y - DEEP).max(SHOWS - hi.y);
        let mut x = at.x;
        if y + lo.y < -jaws.over {
            if hi.x - lo.x <= 2.0 * jaws.between {
                x = x.clamp(-jaws.between - lo.x, jaws.between - hi.x);
            } else {
                y = -jaws.over - lo.y;
            }
        }
        // (Where it goes only: a saw's handle over the jaw's other end is in nobody's way.)
        let (left, right) = ((x + lo.x).max(-jaws.half.x), (x + hi.x).min(jaws.half.x));
        let taken = (-FELT..=FELT).filter_map(|k| {
            let x = left.midpoint(right) + 0.5 * (right - left) * f64::from(k) / f64::from(FELT);
            let from =
                into(-jaws.half.z - CLOSE) * Frame64::from_position(DVec3::new(x, HIGH, 0.0));
            let down = mouth.rotation * DVec3::NEG_Y;
            let met = self.aim_skipping(from.position, down, HIGH + DEEP, Some(load))?;
            Some(own.transform_point(met.point).y)
        });
        let taken = taken.max_by(f64::total_cmp);
        let v = InVice {
            on,
            spot: mouth.transform_point(DVec3::new(x, y, 0.5 * (-lo.z - hi.z))),
            turn: (mouth.rotation * lies).normalize(),
            out: mouth.rotation * DVec3::Z,
            deep: -(y + lo.y),
            front: jaw,
        };
        Some((v, taken))
    }
}
