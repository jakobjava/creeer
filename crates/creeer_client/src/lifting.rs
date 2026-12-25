//! What has no handle, picked up, is raised clear of what it lay among, comes at that height to
//! whoever took it, and sinks to where it is carried only there, as they would; and it is held
//! clear of what is under it from then on. (Straight to where it is carried, a board sank as it
//! swept over the bench, 30 cm in a tenth of a second, and broke the hook off its edge.)

use super::Holding;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::message::Hold;
use creeer_server::client::{Connection, Rests};

use std::time::Instant;

/// So far over where it lay it is clear (m).
const CLEAR: f64 = 0.12;
/// It comes to the body from so far up on, a part of that: not all at once when it is clear.
const COMES: f64 = 0.6;
/// It is asked so far over that, for the hands to bring it there and not only near (m).
const OVER: f64 = 0.03;
/// So near where it is carried (m) and to how (rad) it is there.
const THERE: (f64, f64) = (0.06, 0.15);
/// Held up by something, it is carried as ever after so long anyway (s).
const LONG: f64 = 1.5;
/// It sinks so fast at most (m/s).
const SINKS: f64 = 0.4;

/// So little higher than it has to be it stays (m): with an edge just under it, it shook.
const SLACK: f64 = 0.015;

#[derive(Debug)]
pub(super) struct Lift {
    from: (DVec3, DQuat),
    since: Instant,
    /// How much of the way to the body it is asked to be (0 to 1), and whether it is there.
    part: f64,
    there: bool,
    sides: Rests,
    /// So much higher it is held than it is carried (m), and when that was.
    higher: (f64, Instant),
}

impl Holding {
    /// `hold` as it is on the way there, for what was just picked up, and over what is under it;
    /// `out`: held out or still by the player, who has it where they want it.
    pub(super) fn lifts(
        &mut self,
        hold: &mut Option<Hold>,
        (out, up): (bool, DVec3),
        c: &Connection,
    ) {
        let theirs = out || self.placing.is_some();
        let (Some(to), Some(load), Some(me)) = (hold, self.load, c.avatar()) else {
            return;
        };
        let Some(pose) = c.poses().get(&load).copied() else {
            return;
        };
        let now = Instant::now();
        let lift = self.lift.get_or_insert_with(|| Lift {
            from: (pose.position, pose.orientation),
            since: now,
            part: 0.0,
            there: false,
            sides: c.resting_sides(),
            higher: (0.0, now),
        });
        lift.there |= theirs || (now - lift.since).as_secs_f64() > LONG;
        if theirs {
            return;
        }
        let (from, turn) = lift.from;
        let risen = (pose.position - from).dot(up) / CLEAR;
        lift.part = ((risen - COMES) / (1.0 - COMES)).clamp(lift.part, 1.0);
        let off = (pose.position - me.position - to.offset).reject_from(up);
        lift.there |= lift.part >= 1.0
            && off.length() < THERE.0
            && pose.orientation.angle_between(to.turn) < THERE.1;
        let start = from - me.position;
        let clears = c.clears((to.offset, to.turn), &lift.sides);
        let was = lift.higher.0;
        let higher = clears.max(if !lift.there {
            (start - to.offset).dot(up) + CLEAR + OVER
        } else if was - clears > SLACK {
            was - SINKS * (now - lift.higher.1).as_secs_f64()
        } else {
            was
        });
        lift.higher = (higher, now);
        if !lift.there {
            let level = start
                .reject_from(up)
                .lerp(to.offset.reject_from(up), lift.part);
            to.offset = level + up * to.offset.dot(up);
            to.turn = turn.slerp(to.turn, lift.part);
        }
        to.offset += up * higher;
    }
}
