//! Snapshot interpolation on the client: entities drawn a little in the past, between the
//! two snapshots around that moment, so they move smoothly however the packets arrive.
//!
//! Positions follow the cubic Hermite curve through both states with their velocities (a
//! falling crate keeps its parabola between snapshots 33 ms apart), orientations the
//! shortest arc. The drawn tick is held back from the newest snapshot by a buffer that
//! fits itself to the measured arrival jitter ([`Playback`]): a quiet link keeps the
//! minimum delay, a jittery one waits longer rather than hitch. The drawn clock itself
//! never jumps: it runs at most [`MAX_DEV`] fast or slow and its rate changes only
//! slowly, so a burst of late snapshots is caught up by time dilation over a second or
//! so instead of a lurch. Past the newest snapshot a body runs on at its velocity for
//! [`EXTRAPOLATE`] ticks, then eases to a stop over [`TAPER`] more; when snapshots
//! resume, the difference between where it was drawn and where they put it is blended
//! away along a quintic curve matching its offset, velocity and acceleration there
//! (C² at both ends), over at least [`BLEND_TICKS`] ticks and longer for a larger
//! correction, so there is no pop and no step in any of them.
//!
//! All times here are server ticks unless said otherwise; `dt` is seconds a tick.

use crate::entity::EntityId;
use crate::quant::BodyState;
use crate::snapshot::Receiver;
use creeer_math::glam::{DQuat, DVec3};
use std::collections::BTreeMap;

/// The least the world is drawn behind the server (ticks: two snapshots, 67 ms at the
/// server's 30 snapshots a second). A link with no jitter keeps exactly this.
pub const MIN_DELAY: f64 = 4.0;
/// The most the buffer ever waits (ticks, 200 ms): past this the drawn world would lag
/// too far behind the player's own hands for the wait to be worth the smoothness.
pub const MAX_DELAY: f64 = 12.0;
/// Ticks of buffer bought per tick of measured arrival jitter (RFC 3550's estimator,
/// below): a buffer must cover the spread of arrival spacings, not their mean.
const JITTER_GAIN: f64 = 2.0;
/// How much of the newest snapshot's phase the target clock takes on each arrival
/// (1/8: a time constant of eight snapshots, about a quarter of a second at 30 a
/// second), so one bunched arrival does not step the clock.
const PHASE_PER_SNAPSHOT: f64 = 0.125;
/// The lag error (ticks) the commanded rate deviation is proportional to: at
/// `DEV_TAU` ticks of error it would ask for a deviation of 1.0, so it saturates
/// at [`MAX_DEV`] from `DEV_TAU` · `MAX_DEV` = 7.5 ticks of error on.
const DEV_TAU: f64 = 30.0;
/// The fastest the drawn clock may run relative to the local clock (a drawing speed
/// of 0.75 to 1.25): time dilation, used to catch up and to grow the buffer.
const MAX_DEV: f64 = 0.25;
/// How fast that rate deviation may itself change, per tick of local time elapsed
/// (0.12 a second): a body at 8.5 m/s then gains at most about 1 m/s² of clock
/// acceleration, and about 120 m/s³ of clock jerk when the change reverses.
const DEV_SLEW: f64 = 0.002;
/// Lag error (ticks) past which the clock is reset onto the packets, as before: a
/// stall or jump of half a second or more is not dilated away over seconds.
const RESET: f64 = 30.0;
/// Ticks past the newest snapshot a body runs on at its full velocity before easing.
pub const EXTRAPOLATE: f64 = 4.0;
/// Ticks over which the run-on velocity then eases to nothing (its integral adds half
/// of this again: a body held long enough stops [`EXTRAPOLATE`] + `TAPER` / 2 ticks'
/// travel past the newest snapshot, 10 ticks in all).
const TAPER: f64 = 12.0;
/// The fewest ticks over which a resumed snapshot's correction is blended away
/// (0.4 s); a larger correction takes longer (`clock::Playback::blend_span`).
const BLEND_TICKS: f64 = 24.0;

/// Where an entity is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Position (m).
    pub position: DVec3,
    /// Orientation.
    pub orientation: DQuat,
}

mod clock;
mod easing;

pub use clock::Playback;

/// Every entity's pose at server tick `tick` from the snapshots alone (no blends):
/// between the two around it, run on past the newest.
fn sample_at(receiver: &Receiver, tick: f64, dt: f64) -> BTreeMap<EntityId, Pose> {
    sample_at_derivs(receiver, tick, dt)
        .into_iter()
        .map(|(id, (pose, _, _))| (id, pose))
        .collect()
}

/// As [`sample_at`], with each pose's velocity and acceleration with respect to the
/// tick (m a tick, m a tick²): what a resumed snapshot changed, for blending back.
fn sample_at_derivs(
    receiver: &Receiver,
    tick: f64,
    dt: f64,
) -> BTreeMap<EntityId, (Pose, DVec3, DVec3)> {
    let snapshots: Vec<_> = receiver.snapshots().collect();
    let Some(newest) = snapshots.last() else {
        return BTreeMap::new();
    };
    let still = |s: &BodyState| (pose(s), DVec3::ZERO, DVec3::ZERO);
    let after = snapshots.iter().position(|s| f64::from(s.tick) > tick);
    match after {
        // Before the oldest: the oldest as it is.
        Some(0) => snapshots[0]
            .states
            .iter()
            .map(|(id, s)| (*id, still(s)))
            .collect(),
        // Between two. The rule, stated once: a body is drawn from the first
        // snapshot that has it. In both snapshots it interpolates; only in the
        // later one it is absent until that snapshot's tick (never drawn at its
        // future pose); only in the earlier one it stays at that snapshot's pose
        // until the later one drops it. So everything drawn in this span is in
        // the earlier snapshot, and at its tick this is that snapshot exactly.
        Some(k) => {
            let (a, b) = (snapshots[k - 1], snapshots[k]);
            let span = f64::from(b.tick - a.tick);
            let u = (tick - f64::from(a.tick)) / span;
            a.states
                .iter()
                .map(|(id, sa)| {
                    let sampled = match b.states.get(id) {
                        Some(sb) => between_derivs(sa, sb, u, span, dt),
                        None => still(sa),
                    };
                    (*id, sampled)
                })
                .collect()
        }
        // After the newest: run on, easing to a stop.
        None => {
            let ahead = tick - f64::from(newest.tick);
            newest
                .states
                .iter()
                .map(|(id, s)| (*id, extrapolate_derivs(s, ahead, dt)))
                .collect()
        }
    }
}

fn pose(s: &BodyState) -> Pose {
    Pose {
        position: s.position(),
        orientation: s.orientation(),
    }
}

/// The state run on `ahead` ticks at its velocity: full speed for [`EXTRAPOLATE`]
/// ticks, then the speed eases to nothing over [`TAPER`] ticks (smootherstep down,
/// so velocity and acceleration both meet the run-on continuously), stopping
/// `EXTRAPOLATE` + `TAPER` / 2 ticks' travel out. Those asleep stay put.
fn extrapolate(s: &BodyState, ahead: f64, dt: f64) -> Pose {
    let mut p = pose(s);
    if s.asleep || ahead <= 0.0 {
        return p;
    }
    let seconds = run_ticks(ahead) * dt;
    p.position += s.velocity() * seconds;
    p.orientation = (DQuat::from_scaled_axis(s.spin() * seconds) * p.orientation).normalize();
    p
}

/// The run-on pose with its velocity and acceleration with respect to the tick
/// (m a tick, m a tick²): the speed factor is [`run_speed`], its slope the easing.
fn extrapolate_derivs(s: &BodyState, ahead: f64, dt: f64) -> (Pose, DVec3, DVec3) {
    let pose = extrapolate(s, ahead, dt);
    if s.asleep || ahead <= 0.0 {
        return (pose, DVec3::ZERO, DVec3::ZERO);
    }
    let v = s.velocity();
    (pose, v * dt * run_speed(ahead), v * dt * run_slope(ahead))
}

/// The fraction of its velocity a body keeps `ahead` ticks past the newest snapshot.
fn run_speed(ahead: f64) -> f64 {
    if ahead <= EXTRAPOLATE {
        1.0
    } else if ahead >= EXTRAPOLATE + TAPER {
        0.0
    } else {
        1.0 - smootherstep((ahead - EXTRAPOLATE) / TAPER)
    }
}

/// The slope of [`run_speed`] per tick (negative through the taper, none outside).
fn run_slope(ahead: f64) -> f64 {
    if !(EXTRAPOLATE..EXTRAPOLATE + TAPER).contains(&ahead) {
        return 0.0;
    }
    let s = (ahead - EXTRAPOLATE) / TAPER;
    -30.0 * s * s * (1.0 - s) * (1.0 - s) / TAPER
}

/// Effective ticks run on when `ahead` ticks past the newest snapshot.
fn run_ticks(ahead: f64) -> f64 {
    if ahead <= EXTRAPOLATE {
        return ahead;
    }
    if ahead >= EXTRAPOLATE + TAPER {
        return EXTRAPOLATE + TAPER * 0.5;
    }
    let s = (ahead - EXTRAPOLATE) / TAPER;
    let (s2, s3) = (s * s, s * s * s);
    // The integral of the easing speed (1 - smootherstep) over the taper.
    EXTRAPOLATE + TAPER * (s - (2.5 * s2 * s2 - 3.0 * s3 * s2 + s3 * s3))
}

/// The smootherstep of `s` in [0, 1]: 0 at the ends with zero slope and curvature
/// there, 1 in the middle of the range's width.
fn smootherstep(s: f64) -> f64 {
    s * s * s * (s * (s * 6.0 - 15.0) + 10.0)
}

/// The Hermite blend of `a` and `b` at `u` in [0, 1], `span` seconds apart.
fn between(a: &BodyState, b: &BodyState, u: f64, span: f64) -> Pose {
    let (p0, p1) = (a.position(), b.position());
    let (v0, v1) = (a.velocity() * span, b.velocity() * span);
    let (u2, u3) = (u * u, u * u * u);
    let position = p0 * (2.0 * u3 - 3.0 * u2 + 1.0)
        + v0 * (u3 - 2.0 * u2 + u)
        + p1 * (-2.0 * u3 + 3.0 * u2)
        + v1 * (u3 - u2);
    Pose {
        position,
        orientation: a.orientation().slerp(b.orientation(), u),
    }
}

/// [`between`] with its velocity and acceleration with respect to the tick (m a
/// tick, m a tick²): the Hermite curve's own derivatives, `span` ticks apart.
fn between_derivs(
    a: &BodyState,
    b: &BodyState,
    u: f64,
    span: f64,
    dt: f64,
) -> (Pose, DVec3, DVec3) {
    let pose = between(a, b, u, span * dt);
    let span_sec = span * dt;
    let (p0, p1) = (a.position(), b.position());
    let (v0, v1) = (a.velocity() * span_sec, b.velocity() * span_sec);
    let u2 = u * u;
    let dpose = p0 * (6.0 * u2 - 6.0 * u)
        + v0 * (3.0 * u2 - 4.0 * u + 1.0)
        + p1 * (-6.0 * u2 + 6.0 * u)
        + v1 * (3.0 * u2 - 2.0 * u);
    let d2pose = p0 * (12.0 * u - 6.0)
        + v0 * (6.0 * u - 4.0)
        + p1 * (-12.0 * u + 6.0)
        + v1 * (6.0 * u - 2.0);
    (pose, dpose / span, d2pose / (span * span))
}

#[cfg(test)]
mod tests;
