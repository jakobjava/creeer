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
/// It comes the whole way in so long at least (s), and a frame counts for so long at most: after
/// one that took a quarter of a second it goes on from where it was. (All at once, the hands threw
/// a board round at 2.6 m/s, its corner into the strip on the bench's edge, ADR-0156.)
const COMES_IN: f64 = 0.45;
const FRAME: f64 = 1.0 / 30.0;
/// Held up by something, it is carried as ever after so long anyway (s).
const LONG: f64 = 1.5;
/// So far ahead of where it is the hands pull it along a shaft it is on (m).
const PULLS: f64 = 0.08;
/// It sinks so fast at most (m/s).
const SINKS: f64 = 0.4;

/// So little higher than it has to be it stays (m): with an edge just under it, it shook.
const SLACK: f64 = 0.015;

/// How much of the way to the body it is asked to be, risen `risen` of the way it is lifted (or
/// not waited for any longer), `dt` after it was asked to be `part` of it.
fn comes(part: f64, risen: Option<f64>, dt: f64) -> f64 {
    let may = risen.map_or(1.0, |r| ((r - COMES) / (1.0 - COMES)).clamp(0.0, 1.0));
    may.clamp(part, (part + dt.min(FRAME) / COMES_IN).min(1.0))
}

/// How much higher than it is carried it is held, `was` so high `dt` ago, where it has to be
/// `clears` high: on its way at `least` so high and never lower again, and there it sinks slowly.
/// (An edge that comes over a jaw or leaves it by a hair changes what it has to be by 10 cm; asked
/// up and down by that from frame to frame, a board beat the strip with all it bears, ADR-0156.)
fn keeps(was: f64, clears: f64, least: Option<f64>, dt: f64) -> f64 {
    clears.max(match least {
        Some(least) => was.max(least),
        None if was - clears > SLACK => was - SINKS * dt.min(FRAME),
        None => was,
    })
}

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

impl Lift {
    /// Whether it is on its way in yet.
    pub(super) fn comes(&self) -> bool {
        !self.there
    }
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
        lift.there |= theirs;
        if theirs {
            return;
        }
        // (Off the shaft that goes through it first, along that.)
        if let Some(s) = c.off_shaft((pose.position, pose.orientation), &lift.sides) {
            let place = (pose.position - s.spot).dot(s.out);
            let on = (s.far - place).clamp(0.0, PULLS);
            // (On the shaft's own line: from where it is, it sagged and rose off that.)
            to.offset = s.spot + s.out * (place + on) - me.position;
            to.turn = s.turn;
            (lift.from, lift.since) = ((pose.position, pose.orientation), now);
            return;
        }
        let (from, turn) = lift.from;
        let risen = (pose.position - from).dot(up) / CLEAR;
        let late = (now - lift.since).as_secs_f64() > LONG;
        let dt = (now - lift.higher.1).as_secs_f64();
        // (It turns and comes only as far as it is high enough for already: a board of 32 cm
        // raised 12 cm and turned by 60 degrees on its way hung 19 cm down.)
        let start = from - me.position;
        let on_the_way = |part: f64| {
            let level = start.reject_from(up).lerp(to.offset.reject_from(up), part);
            (level + up * to.offset.dot(up), turn.slerp(to.turn, part))
        };
        let next = comes(lift.part, (!late).then_some(risen), dt);
        let mut room = 0.0;
        if !lift.there {
            room = c.clears(on_the_way(next), &lift.sides);
            let high = (pose.position - me.position - to.offset).dot(up);
            if late || high > room - OVER {
                lift.part = next;
            }
        }
        let off = (pose.position - me.position - to.offset).reject_from(up);
        let near = off.length() < THERE.0 && pose.orientation.angle_between(to.turn) < THERE.1;
        lift.there |= lift.part >= 1.0 && (near || late);
        let clears = c.clears((to.offset, to.turn), &lift.sides);
        let least = (!lift.there).then_some((start - to.offset).dot(up) + CLEAR + OVER);
        let higher = keeps(lift.higher.0, clears.max(room), least, dt);
        lift.higher = (higher, now);
        if !lift.there {
            (to.offset, to.turn) = on_the_way(lift.part);
        }
        to.offset += up * higher;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It comes once it is clear, as fast frames show it, and no farther in a frame that took
    /// long: what is held is never asked to be somewhere else all at once.
    #[test]
    fn after_a_long_frame_it_goes_on_from_where_it_was() {
        assert!(comes(0.0, Some(0.5), 0.016) <= 0.0, "among the rest yet");
        let step = comes(0.0, Some(1.0), 0.25);
        assert!((step - FRAME / COMES_IN).abs() < 1e-12, "{step}");
        assert!(comes(0.4, Some(0.0), 0.016) >= 0.4, "never back");
        let mut part = 0.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few dozen
        for _ in 0..(COMES_IN * 60.0).ceil() as usize {
            part = comes(part, Some(1.0), 1.0 / 60.0);
        }
        assert!(part >= 1.0 - 1e-9, "there in {COMES_IN} s: {part}");
        assert!(comes(0.95, None, 0.25) >= 1.0, "held up, it comes anyway");
    }

    /// Told in one frame that it has to be 10 cm higher and in the next that it need not, it is not
    /// drawn up and down by the hands.
    #[test]
    fn it_does_not_bob_on_its_way() {
        for least in [Some(0.14), None] {
            let mut was = 0.24;
            for k in 0..30 {
                let now = keeps(was, if k % 2 == 0 { 0.14 } else { 0.24 }, least, 1.0 / 60.0);
                assert!(
                    now <= 0.24 && was - now <= SINKS * FRAME,
                    "{was} m, then {now}"
                );
                assert!(least.is_none() || now >= 0.24, "lower on its way: {now} m");
                was = now;
            }
        }
    }
}
