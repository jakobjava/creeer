//! Where the work is seen from (`work_view.rs`, ADR-0150): the eyes' own place for it, unless
//! something hides the edge from there, a cog's next tooth say; then as little round it or higher
//! as sees it. The feet and the arm go round with them.

use super::At;
use super::wood::{Lie, cast};
use creeer_math::det;
use creeer_math::glam::{DQuat, DVec3};
use creeer_server::Connection;

/// The places tried round the work, to either side, and higher: how many, and how far apart (rad).
const ROUND: (u32, f64) = (6, 0.22);
const HIGHER: (u32, f64) = (4, 0.17);
/// No nearer to straight over it than this (rad).
const STEEP: f64 = 0.16;
/// So much of the work is to be seen as it is begun, and to stay with a place later (shares); of
/// a place that shows less, more counts so much (rad for all of it).
const ENOUGH: f64 = 0.99;
const STILL: f64 = 0.7;
const MORE: f64 = 6.0;
/// No room to stand behind it is as bad as so far round (rad): their own body was in the view.
const NO_ROOM: f64 = 2.0;
/// A face whose normal is no nearer to up than this (its cosine) stands upright.
const UPRIGHT: f64 = 0.5;
/// Going round it costs so much, and so much more each rad off the side they are on (rad).
const AS_ROUND: f64 = 0.4;
const THEIR_SIDE: f64 = 0.8;
/// The fist on the handle hides what is behind it: its half width, and how far it is up from the
/// handle (m).
const FIST: f64 = 0.055;
const KNUCKLES: f64 = 0.02;
/// A face is seen from no flatter than this (the cosine from its normal).
const FLATTEST: f64 = 0.35;
/// The places to be seen: on the edge (m from its middle), over the face before and behind it
/// (m: all of a cog's tooth, so that one place does for it), and how far off the wood (m).
const ALONG: [f64; 5] = [-0.03, -0.009, 0.0, 0.009, 0.03];
const AHEAD: [f64; 7] = [0.0, 0.012, -0.012, 0.03, -0.03, 0.05, -0.05];
const OFF: f64 = 1.0e-3;
/// Having gone so far (m) the work is looked at anew.
const GONE: f64 = 0.015;

/// How far the eyes are from their own place: round the work about up, and higher (rad).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Sight {
    now: (f64, f64),
    to: (f64, f64),
    /// Where the work was when that was found.
    found: DVec3,
}

/// The places at the edge that are to be seen.
fn places(c: &Connection, lie: &Lie, half: f64) -> Vec<DVec3> {
    let across = lie.along.cross(lie.into);
    (ALONG
        .iter()
        .filter(|a| a.abs() <= half)
        .flat_map(|a| AHEAD.map(|w| (*a, w))))
    .filter_map(|(a, w)| lie.face(c, lie.on + lie.along * a + across * w))
    .map(|p| p - lie.into * OFF)
    .collect()
}

/// The share of `places` seen from `eyes`, a `fist` there.
fn seen(c: &Connection, places: &[DVec3], eyes: DVec3, fist: DVec3) -> f64 {
    let clear = |p: &&DVec3| {
        let far = (eyes - **p).length();
        let way = (eyes - **p) / far;
        let past = (fist - **p).dot(way).clamp(0.0, far);
        (**p + way * past - fist).length() > FIST && cast(c, **p, way, far).is_none()
    };
    #[allow(clippy::cast_precision_loss)] // some thirty
    let share = |n: usize| n as f64 / places.len().max(1) as f64;
    share(places.iter().filter(clear).count())
}

impl At {
    /// `off` from the work, gone round it and higher.
    fn turned(&self, off: DVec3, (round, higher): (f64, f64)) -> DVec3 {
        let up = self.centre.normalize();
        let off = DQuat::from_axis_angle(up, round) * off;
        let (rise, level) = (off.dot(up), off.reject_from(up));
        let (Some(level), flat) = (level.try_normalize(), level.length()) else {
            return off;
        };
        let was = det::atan2(rise, flat);
        let most = (0.5 * std::f64::consts::PI - STEEP).max(was);
        let (sin, cos) = det::sin_cos((was + higher).min(most));
        (level * cos + up * sin) * off.length()
    }

    /// The eyes' place, by what sees the work.
    pub(super) fn sees_from(&self, off: DVec3) -> DVec3 {
        if self.sight.now == (0.0, 0.0) {
            return off;
        }
        self.turned(off, self.sight.now)
    }

    /// A level way as it is for them, gone round the work.
    pub(super) fn gone_round(&self, way: DVec3) -> DVec3 {
        DQuat::from_axis_angle(self.centre.normalize(), self.sight.now.0) * way
    }

    /// Whether a body has room behind the eyes, gone `round` the work. (Round what lies flat the
    /// feet find a place of their own.)
    fn has_stand(&mut self, c: &Connection, round: f64) -> bool {
        if self.lie.into.dot(self.centre.normalize()).abs() > UPRIGHT {
            return true;
        }
        let now = std::mem::replace(&mut self.sight.now, (round, 0.0));
        let room = self.has_room_back(c);
        self.sight.now = now;
        room
    }

    /// Where the hand on the handle is, the eyes gone `round` the work.
    fn fist(&self, round: f64) -> DVec3 {
        let up = self.centre.normalize();
        let grip = self.tool().1;
        let along = (grip - self.lie.on).dot(self.lie.along);
        let toward = self
            .lie
            .along
            .dot(DQuat::from_axis_angle(up, round) * self.back());
        // (Gone round it the handle is toward them: `sights`.)
        let turned = if round != 0.0 && along * toward < 0.0 {
            2.0 * along
        } else {
            0.0
        };
        grip - self.lie.along * turned + up * KNUCKLES
    }

    /// Where the work is seen from: as they are, if that shows `enough` of it; else the best place.
    fn finds(&mut self, c: &Connection, enough: f64) -> (f64, f64) {
        let places = places(c, &self.lie, 0.5 * self.blade.edge.length);
        let (own, on, as_is) = (self.eyes_off(), self.lie.on, self.sight.to);
        let hidden = |at: &At, to: (f64, f64)| {
            let fist = at.fist(to.0);
            (ENOUGH - seen(c, &places, on + at.turned(own, to), fist)).max(0.0)
        };
        if places.is_empty() || hidden(self, as_is) <= ENOUGH - enough && self.has_stand(c, as_is.0)
        {
            return as_is;
        }
        let up = self.centre.normalize();
        let theirs = (self.centre - on).reject_from(up).normalize_or(up);
        let mut best = (f64::MAX, as_is);
        for r in 0..=2 * ROUND.0 {
            let round = (f64::from(r) - f64::from(ROUND.0)) * ROUND.1;
            let cramped = if self.has_stand(c, round) {
                0.0
            } else {
                NO_ROOM
            };
            for h in 0..=HIGHER.0 {
                let at = (round, f64::from(h) * HIGHER.1);
                let off = self.turned(own, at).normalize();
                let side = off.reject_from(up).normalize_or(theirs);
                let flat = (FLATTEST + off.dot(self.lie.into)).max(0.0);
                let worse = AS_ROUND * round.abs()
                    + at.1
                    + cramped
                    + THEIR_SIDE * det::acos(side.dot(theirs).clamp(-1.0, 1.0))
                    + MORE * (hidden(self, at) + flat);
                if worse < best.0 {
                    best = (worse, at);
                }
            }
        }
        best.1
    }

    /// As the blade is laid: where it is seen from; and gone round it, the handle is toward them.
    pub(super) fn sights(&mut self, c: &Connection) {
        self.sight.to = self.finds(c, ENOUGH);
        (self.sight.now, self.sight.found) = (self.sight.to, self.lie.on);
        if self.sight.to.0 == 0.0 || self.push.is_none() {
            return;
        }
        let back = self.gone_round(self.back());
        if self.lie.along.dot(back) > 0.0 {
            self.lie.along = -self.lie.along;
        }
        self.push = Some(super::Push::new(&self.lie, self.right()));
    }

    /// A frame of it: gone on to where it is hidden, the eyes go where they see it. (The view
    /// never moves but with the work.)
    pub(super) fn keeps_sight(&mut self, soon: f64, c: &Connection) {
        if (self.lie.on - self.sight.found).length() > GONE {
            self.sight.to = self.finds(c, STILL);
            self.sight.found = self.lie.on;
        }
        let (now, to) = (&mut self.sight.now, self.sight.to);
        now.0 += (to.0 - now.0) * soon;
        now.1 += (to.1 - now.1) * soon;
    }
}
