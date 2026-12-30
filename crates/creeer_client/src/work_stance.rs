//! Where the body stands to work (`work_view.rs`), and how it steps there: back from the cut the
//! way it is looked at, or as little round it as a body has room. (Looking along a bench, the
//! place straight back from the cut is in the bench: the player walked into it and threw it over;
//! seen 2026-12-25, once taking a tool up led them along it.)

use super::bore::STANDS_BIT;
use super::{At, STANDS, STANDS_PUSHED, STEPS};
use creeer_math::glam::{DQuat, DVec3};
use creeer_server::Connection;

/// The places round the work tried to either side: how many, and how far apart (rad).
const ROUND: (u32, f64) = (7, 0.26);
/// How much farther back they may stand (m), so many steps of so much; and how far round (rad) is
/// as good as a metre back.
const BACK: (u32, f64) = (4, 0.07);
const AS_ROUND: f64 = 3.0;
/// Before a piece that stands they stand by where the hand works, in the middle of its stroke, not by
/// the work: how far back from the hand (m) with a handle across the blade, as a saw's, and with one in
/// line with it, as a file's; and how far to its left, the right shoulder behind it. So far from the
/// shoulder no joint of the wrist goes past 10 degrees with a saw all along its stroke; a file is held
/// from over it, leaning in. (0.62 m from the work, whatever the tool: the arm was straight out, and the wrist at
/// the end of its range as long as they filed; measured 2026-12-30.)
const FROM_HAND: (f64, f64) = (0.22, 0.29);
const BESIDE: f64 = 0.13;
/// A body's half width, its arms and what it carries by its side with it (m).
const WIDE: f64 = 0.32;
/// It has room where from this far over its middle to this far under it nothing is (m): a bench,
/// not what a foot steps over.
const TALL: (f64, f64) = (0.25, 0.75);
/// What is in its way is felt for this far ahead (m).
const AHEAD: f64 = 0.36;

/// Whether a body with its middle at `at` has room there, whatever it carries.
fn has_room(c: &Connection, at: DVec3, up: DVec3) -> bool {
    let x = up.any_orthonormal_vector();
    let sides = [x, -x, up.cross(x), x.cross(up)].map(|way| way * WIDE);
    [DVec3::ZERO].iter().chain(&sides).all(|off| {
        let from = at + *off + up * TALL.0;
        c.aim_skipping(from, -up, TALL.0 + TALL.1, c.own_load())
            .is_none()
    })
}

impl At {
    /// The level way back from the work.
    pub(super) fn back(&self) -> DVec3 {
        let up = self.centre.normalize();
        // Back from it, or before a face that stands upright.
        (-self.lie.into - self.facing)
            .reject_from(up)
            .normalize_or(-self.facing)
    }

    /// The level way the hand pushes the tool, away from them.
    fn drawn_along(&self) -> DVec3 {
        let up = self.centre.normalize();
        let along = self.lie.along.reject_from(up).normalize_or(self.facing);
        along * along.dot(self.facing).signum()
    }

    /// What they stand to: the hand, in the middle of its stroke, or the work itself.
    pub(super) fn stands_to(&self) -> DVec3 {
        let held = self.file.filter(|_| self.stands && !self.close());
        held.map_or(self.lie.on, |f| f.tool(0.0).1)
    }

    /// Where the body's middle would be to work there, level with it now: straight back from the
    /// work, or `round` it (rad about up) and `more` from it (m).
    fn stands_at(&self, (round, more): (f64, f64)) -> DVec3 {
        let up = self.centre.normalize();
        let back = self.gone_round(self.back());
        let right = if self.stands && !self.close() {
            self.drawn_along().cross(up)
        } else {
            self.right()
        };
        let (back, (far, left)) = match () {
            () if self.bore.is_some() => (back, STANDS_BIT),
            () if self.close() => (back, STANDS_PUSHED),
            () if self.stands => {
                let (across, in_line) = FROM_HAND;
                let far = if self.blade.in_line() {
                    in_line
                } else {
                    across
                };
                (-self.drawn_along(), (far, BESIDE))
            }
            () => (back, STANDS),
        };
        let off = DQuat::from_axis_angle(up, round)
            * (back * (far + more) - self.gone_round(right) * left);
        self.centre + (self.stood_to + off - self.centre).reject_from(up)
    }

    /// Whether there is room straight back from the work.
    pub(super) fn has_room_back(&self, c: &Connection) -> bool {
        has_room(c, self.stands_at((0.0, 0.0)), self.centre.normalize())
    }

    /// Where it is worked from: there, or where they are if no place has room.
    pub(super) fn stands(&self) -> DVec3 {
        self.stance.map_or(self.centre, |s| self.stands_at(s))
    }

    /// Chooses where to stand to the work: as little round it and back as
    /// has room, the nearer side first.
    pub(super) fn chooses_stance(&mut self, c: &Connection) {
        let up = self.centre.normalize();
        let near = |round: f64| (self.stands_at((round, 0.0)) - self.centre).length_squared();
        let side = if near(ROUND.1) <= near(-ROUND.1) {
            1.0
        } else {
            -1.0
        };
        let mut places: Vec<(f64, f64)> = (0..=BACK.0)
            .flat_map(|b| (0..=ROUND.0).map(move |r| (r, b)))
            .map(|(r, b)| (f64::from(r) * ROUND.1, f64::from(b) * BACK.1))
            .flat_map(|(round, more)| [(side * round, more), (-side * round, more)])
            .collect();
        let worse = |(round, more): (f64, f64)| round.abs() + AS_ROUND * more;
        places.sort_by(|a, b| worse(*a).total_cmp(&worse(*b)));
        self.stance = (places.into_iter()).find(|s| has_room(c, self.stands_at(*s), up));
    }

    /// The step towards it now (m/s): straight, or as little aside as takes the body past what is
    /// in between.
    pub(super) fn steps_towards(&self, c: &Connection) -> DVec3 {
        let up = self.centre.normalize();
        let to = self.stands() - self.centre;
        let (far, way) = (to.length(), to.normalize_or_zero());
        let ahead = far.min(AHEAD);
        (0..=2 * ROUND.0)
            .map(|k| {
                let round = f64::from(k.div_ceil(2)) * ROUND.1;
                DQuat::from_axis_angle(up, if k % 2 == 0 { round } else { -round }) * way
            })
            .find(|way| {
                // (Where it is cramped already it may go on: only never further in.)
                [0.5, 1.0]
                    .iter()
                    .all(|t| has_room(c, self.centre + *way * (ahead * t), up))
            })
            .unwrap_or(DVec3::ZERO)
            * (5.0 * far).min(STEPS)
    }
}

#[cfg(test)]
#[path = "work_stance_tests.rs"]
mod tests;
