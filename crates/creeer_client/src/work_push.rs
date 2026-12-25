//! A blade that is pushed, a knife (ADR-0130): it lies nearly flat on the wood, its edge facing
//! the way it goes, and the mouse moves it over the face as the hand would. Held, it is pressed
//! on and takes a shaving wherever it goes edge first; drawn back it slides.

use super::*;
use creeer_math::det;
use creeer_net::message::{Stroke, Target};

/// How far the blade is raised off the face behind its edge (rad: twelve degrees).
const RAISED: f64 = 0.21;
/// How fast it is pushed at most (m/s), and turned over in the hand (rad/s).
const PUSHED: f64 = 0.7;
const TURNS_OVER: f64 = 14.0;
/// The first of a push that says which way it goes (m).
const SAYS: f64 = 2.5e-3;
/// A push has ended this near to where the hand meant it to (m).
const ENDED: f64 = 1.0e-3;
/// The least told of the last of a push (m).
const LAST: f64 = 0.4e-3;
/// A wheel notch turns it so far (rad: six degrees).
pub(super) const NOTCH_PUSHED: f64 = 0.105;

/// Where the left hand may lie (m from the blade: farther, and to the left), the best first; how
/// clear of the blade it is, and how far from it it stays where it lay (m).
const PLACES: [(f64, f64); 13] = [
    (-0.02, 0.15),
    (-0.05, 0.15),
    (0.03, 0.18),
    (0.10, 0.13),
    (0.14, 0.06),
    (0.16, 0.03),
    (0.16, 0.0),
    (0.16, -0.03),
    (0.12, 0.20),
    (0.18, 0.12),
    (0.20, 0.08),
    (0.20, 0.03),
    (0.20, -0.03),
];
const CLEAR: f64 = 0.12;
const FAR: f64 = 0.26;
/// Turned farther round than this, the handle away from the hand, it is taken the other way
/// round (the cosine to the way a handle comes easiest to the hand), and how soon (1/s).
const AWAY: f64 = -0.05;
const TAKEN_ROUND: f64 = 12.0;

/// How far `p` is from the line from `a` to `b` (m).
fn off_line(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let long = b - a;
    let share = ((p - a).dot(long) / long.length_squared()).clamp(0.0, 1.0);
    (p - (a + long * share)).length()
}

/// How a pushed blade is held and where it goes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Push {
    /// Which side of the blade its edge faces (+1: along x into), and how far round the hand has
    /// turned it (rad about its length, from facing -1's way to +1's).
    pub side: f64,
    round: f64,
    /// Where the hand means the edge.
    to: DVec3,
    /// Where the push was last told to, while there is one; and whether its way is settled.
    from: Option<DVec3>,
    settled: bool,
    /// Where the hand has gone meanwhile, the button let go before the blade was where the push
    /// was to end: it ends there first.
    later: DVec3,
    /// How far it has yet to go to be the other way round in the hand (rad).
    pub taken: f64,
}

impl Push {
    /// A blade laid at `lie`, to be pushed to the player's left first.
    pub fn new(lie: &Lie, right: DVec3) -> Self {
        let side = if lie.along.cross(lie.into).dot(right) < 0.0 {
            1.0
        } else {
            -1.0
        };
        Self {
            side,
            round: Self::full(side),
            to: lie.on,
            from: None,
            settled: false,
            later: DVec3::ZERO,
            taken: 0.0,
        }
    }

    /// Whether the blade, at `on`, has yet to end the push it is in.
    fn ends(&self, on: DVec3) -> bool {
        self.settled && (self.to - on).length() > ENDED
    }

    fn full(side: f64) -> f64 {
        if side > 0.0 {
            RAISED
        } else {
            std::f64::consts::PI - RAISED
        }
    }

    /// The way the edge faces, square to the blade's length.
    pub fn faces(&self, lie: &Lie) -> DVec3 {
        let (sin, cos) = det::sin_cos(self.round);
        lie.along.cross(lie.into) * cos + lie.into * sin
    }

    /// How far round its handle the hand has it: the arm comes from where the shoulder is (its
    /// way from there `arm`), whichever way the edge faces.
    pub fn round_in_hand(&self, lie: &Lie, arm: DVec3) -> f64 {
        let (edge, side) = (self.faces(lie), lie.along.cross(self.faces(lie)));
        det::atan2(arm.dot(side), arm.dot(edge))
    }

    /// Its handle to the other side: the edge lies and faces as it did.
    fn take_round(&mut self, lie: &mut Lie) {
        lie.along = -lie.along;
        self.side = -self.side;
        self.round = std::f64::consts::PI - self.round;
        self.taken += std::f64::consts::PI;
    }

    /// The way it is pushed over the face.
    pub fn way(&self, lie: &Lie) -> DVec3 {
        lie.along.cross(lie.into) * self.side
    }
}

impl WorkView {
    /// The edge pushed over the wood now, if one is.
    pub(crate) fn pushing(&self) -> Option<crate::shaving_fx::Pushed> {
        let at = self.at.as_ref().filter(|_| !self.leaving)?;
        let push = at.push.filter(|p| p.settled)?;
        Some(crate::shaving_fx::Pushed {
            body: at.lie.body,
            on: at.lie.on,
            into: at.lie.into,
            way: push.way(&at.lie),
        })
    }
}

impl At {
    /// Whether a left hand at `p` is clear of the blade, and its arm of the hand on the handle
    /// (seen from over the wood, where the eyes are).
    fn clear(&self, p: DVec3) -> bool {
        let grip = self.tool().1;
        let tip = self.lie.on + self.lie.along * (0.5 * self.blade.edge.length);
        let shoulder = self.eyes() - self.right() * ASIDE;
        let over = |v: DVec3| v.reject_from(self.lie.into);
        off_line(p, grip, tip) > CLEAR && off_line(over(grip), over(shoulder), over(p)) > CLEAR
    }

    /// The left hand holds the wood down beside the blade or past it, and stays there until the
    /// blade comes near or goes far. (Before an upright face its arm would cross the view.)
    pub(super) fn steadies(&mut self, c: &Connection) {
        let (into, right) = (self.lie.into, self.right());
        // (Beside a point, never in the way of its line.)
        let beside = if self.point.is_some() { 0.12 } else { f64::MIN };
        if !self.close() || into.dot(self.centre.normalize()).abs() < 0.5 {
            self.steadied = None;
            return;
        }
        let flat = |on: DVec3| {
            let (id, p, n) = hit_from_above(c, on, into)?;
            (id == self.lie.body && n.dot(into) < -0.9 && self.clear(p)).then_some(p)
        };
        let stays = self.steadied.filter(|p| {
            let off = *p - self.lie.on;
            off.length() < FAR && off.dot(right) < 0.08
        });
        self.steadied = stays.and_then(flat).or_else(|| {
            (PLACES.into_iter())
                .filter(|(_, left)| *left >= beside)
                .find_map(|(far, left)| flat(self.lie.on + self.facing * far - right * left))
        });
    }

    /// Where that hand lies: the point, the wood's normal there and the way its fingers point.
    pub(super) fn rests(&self) -> Option<(DVec3, DVec3, DVec3)> {
        let fingers = (self.facing * 0.8 + self.right() * 0.6).normalize();
        self.steadied.map(|p| (p, -self.lie.into, fingers))
    }

    /// The handle turned away from the hand, the hand takes it the other way round: the edge
    /// lies and faces as it did.
    pub(super) fn takes_round(&mut self) {
        let easy = self.right() * 0.7 - self.facing * 0.7;
        let Some(push) = &mut self.push else { return };
        if easy.dot(-self.lie.along) < AWAY {
            push.take_round(&mut self.lie);
        }
    }

    /// The button pressed or let go on a blade that is pushed.
    pub(super) fn press_push(&mut self) {
        let on = self.lie.on;
        if let Some(push) = &mut self.push
            && self.held
        {
            (push.to, push.settled, push.later) = (on, false, DVec3::ZERO);
        }
    }

    /// The hand moved the blade `by` over the face: wherever there is wood by it.
    pub(super) fn slide(&mut self, by: DVec3, c: &Connection) {
        let (up, right) = (self.centre.normalize(), self.right());
        let (lie, held) = (self.lie, self.held);
        let Some(push) = &mut self.push else { return };
        if !held && push.ends(lie.on) {
            push.later += by;
            return;
        }
        let to = push.to + by + std::mem::take(&mut push.later);
        if !lie.near(c, to, (right, self.facing)) || !reach::within(self.centre, up, to) {
            return;
        }
        push.to = to;
        // The start of a push says which way: the hand turns the edge to face it.
        let gone = (to - lie.on).dot(lie.along.cross(lie.into));
        if held && !push.settled && gone.abs() > SAYS {
            (push.side, push.settled) = (gone.signum(), true);
        }
    }

    /// A frame of it: it follows the hand, no faster than one pushes; and what is to be told.
    pub(super) fn pushes(&mut self, dt: f64, c: &Connection) -> Option<Stroke> {
        let push = self.push.as_mut()?;
        let pressed = self.held || push.ends(self.lie.on);
        push.taken *= (1.0 - TAKEN_ROUND * dt).max(0.0);
        let turn = Push::full(push.side) - push.round;
        push.round += turn.clamp(-TURNS_OVER * dt, TURNS_OVER * dt);
        let step =
            ((push.to - self.lie.on) * (FOLLOWS * dt).min(1.0)).clamp_length_max(PUSHED * dt);
        let ready = !pressed || (push.settled && turn.abs() < 0.3);
        // (Along itself it goes with the hand at once. It waited for a push to say which way: held
        // and moved along the blade it stood still, and jumped as it was let go; the user,
        // 2026-12-25: "the game freezes", "only during the click".)
        self.lie.on += if ready {
            step
        } else {
            step.project_onto(self.lie.along)
        };
        if let Some(on) = self.lie.face(c, self.lie.on) {
            push.to += on - self.lie.on;
            self.lie.on = on;
        }
        let on = self.lie.on;
        if !push.settled {
            // (What it slid before the push is none of it.)
            push.from = None;
        }
        let from = *push.from.get_or_insert(on);
        let swept = (on - from).reject_from(self.lie.into);
        let forward = swept.dot(push.way(&self.lie));
        let now = c.drawn_at();
        let due = if pressed {
            forward > TOLD && now >= self.told + EVERY
        } else {
            forward > LAST && push.settled
        };
        if !pressed || forward < 0.0 || due {
            push.from = pressed.then_some(on);
        }
        if !pressed {
            push.settled = false;
        }
        if !due {
            return None;
        }
        self.told = now;
        Some(Stroke {
            target: Target {
                body: Some(self.lie.body),
                at: on,
                seen: now,
            },
            into: self.lie.into,
            along: self.lie.along,
            travel: 0.0,
            swept,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lie on a face with normal `out`, the edge along `along`.
    fn lie(out: DVec3, along: DVec3) -> Lie {
        Lie::at(DVec3::ZERO, -out, along)
    }

    /// Laid down it faces the player's left, nearly flat; turned over, the right.
    #[test]
    fn its_edge_faces_the_way_it_is_pushed() {
        // On a bench top, looking along +z (their right is -x), and on an upright face.
        for (l, facing) in [
            (lie(DVec3::Y, DVec3::Z), DVec3::Z),
            (lie(-DVec3::Z, DVec3::Y), DVec3::Y),
        ] {
            let right = facing.cross(-l.into);
            let mut push = Push::new(&l, right);
            for (side, way) in [(push.side, -right), (-push.side, right)] {
                (push.side, push.round) = (side, Push::full(side));
                assert!((push.way(&l) - way).length() < 1e-12);
                let faces = push.faces(&l);
                assert!((faces.dot(way) - det::cos(RAISED)).abs() < 1e-12);
                assert!(
                    (faces.dot(l.into) - det::sin(RAISED)).abs() < 1e-12,
                    "into it"
                );
            }
        }
    }

    /// Whichever way the edge faces, the hand's arm comes from the player's own side.
    #[test]
    fn the_wrist_stays_as_it_is_when_the_edge_turns_over() {
        let l = lie(-DVec3::Z, DVec3::Y);
        let right = DVec3::Y.cross(-l.into);
        let mut push = Push::new(&l, right);
        let from = l.into * 0.8 - right * 0.5;
        let arm = |push: &Push| {
            // The hand's z, `round` from the tool's y (its edge) toward its z.
            let edge = push.faces(&l);
            let round = push.round_in_hand(&l, from);
            edge * det::cos(round) + l.along.cross(edge) * det::sin(round)
        };
        let one = arm(&push);
        push.side = -push.side;
        push.round = Push::full(push.side);
        assert!((arm(&push) - one).length() < 1e-9);
        assert!(one.dot(l.into) > 0.8 && one.dot(right) < -0.4, "{one}");
    }

    /// Taken the other way round, only the handle has gone to the other side.
    #[test]
    fn taken_round_the_edge_lies_and_faces_as_it_did() {
        let mut l = lie(DVec3::Y, DVec3::Z);
        let mut push = Push::new(&l, -DVec3::X);
        let (way, faces, along) = (push.way(&l), push.faces(&l), l.along);
        push.take_round(&mut l);
        assert!((push.way(&l) - way).length() < 1e-12);
        assert!((push.faces(&l) - faces).length() < 1e-12);
        assert!((l.along + along).length() < 1e-12);
        assert!(
            (Push::full(push.side) - push.round).abs() < 1e-12,
            "settled"
        );
    }

    /// Let go in the middle of a push, it still goes where the hand had gone.
    #[test]
    fn a_push_ends_where_the_hand_went() {
        let l = lie(DVec3::Y, DVec3::Z);
        let mut push = Push::new(&l, -DVec3::X);
        assert!(!push.ends(DVec3::ZERO), "only laid there");
        (push.to, push.settled) = (DVec3::X * 0.012, true);
        assert!(push.ends(DVec3::ZERO));
        assert!(!push.ends(DVec3::X * 0.0115));
    }
}
