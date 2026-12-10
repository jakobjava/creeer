//! The playback clock: the drawn tick, its rate-limited following of the snapshots as
//! they arrive, the buffer fitted to their jitter, and the blends that take an
//! extrapolation's place back when snapshots resume (the curve itself is in the
//! parent module).

use super::{
    BLEND_TICKS, DEV_SLEW, DEV_TAU, JITTER_GAIN, MAX_DELAY, MAX_DEV, MIN_DELAY, PHASE_PER_SNAPSHOT,
    Pose, RESET, SNAP, SNAP_TURN, extrapolate_derivs, sample_at, sample_at_derivs, smootherstep,
};
use crate::entity::EntityId;
use crate::snapshot::Receiver;
use creeer_math::glam::{DQuat, DVec3};
use std::collections::BTreeMap;

/// A correction being blended away, anchored at tick [`Blend::at`]: there the drawn
/// body was [`Blend::offset`] past the interpolated one, moving [`Blend::vel`] (m a
/// tick) differently and accelerating [`Blend::accel`] (m a tick²) differently, and
/// turned by [`Blend::turn`] from it. The position correction follows the quintic
/// Hermite curve through those values to nothing (offset, velocity and acceleration
/// all zero) over [`BLEND_TICKS`], so the drawn body meets the resumed interpolation
/// with its velocity and acceleration intact: no step in any of them. The turn
/// follows the smootherstep down over the same span.
#[derive(Clone, Copy, Debug)]
struct Blend {
    offset: DVec3,
    vel: DVec3,
    accel: DVec3,
    turn: DQuat,
    at: f64,
}

impl Blend {
    /// The quintic correction at `tick`, and its first two derivatives with respect
    /// to the tick (m and m a tick, m a tick²).
    fn curve(&self, tick: f64) -> (DVec3, DVec3, DVec3) {
        let s = ((tick - self.at) / BLEND_TICKS).clamp(0.0, 1.0);
        // Quintic Hermite basis (value, slope, curvature at s = 0; all zero at s = 1)
        // for the offset, the velocity difference scaled by the span, and the
        // acceleration difference scaled by its square.
        let (s2, s3) = (s * s, s * s * s);
        let (s4, s5) = (s2 * s2, s3 * s2);
        let h0 = 1.0 - 10.0 * s3 + 15.0 * s4 - 6.0 * s5;
        let h1 = s - 6.0 * s3 + 8.0 * s4 - 3.0 * s5;
        let h2 = 0.5 * (s2 - 2.0 * s3 + s4);
        let d0 = -30.0 * s2 + 60.0 * s3 - 30.0 * s4;
        let d1 = 1.0 - 18.0 * s2 + 32.0 * s3 - 15.0 * s4;
        let d2 = s - 3.0 * s2 + 2.0 * s3;
        let e0 = -60.0 * s + 180.0 * s2 - 120.0 * s3;
        let e1 = -36.0 * s + 96.0 * s2 - 60.0 * s3;
        let e2 = 1.0 - 6.0 * s + 6.0 * s2;
        let (m0, a0) = (
            self.vel * BLEND_TICKS,
            self.accel * BLEND_TICKS * BLEND_TICKS,
        );
        (
            self.offset * h0 + m0 * h1 + a0 * h2,
            (self.offset * d0 + m0 * d1 + a0 * d2) / BLEND_TICKS,
            (self.offset * e0 + m0 * e1 + a0 * e2) / (BLEND_TICKS * BLEND_TICKS),
        )
    }

    /// What is left of the turn at `tick` (1 at `at`, 0 once blended away).
    fn remaining_turn(&self, tick: f64) -> f64 {
        let s = ((tick - self.at) / BLEND_TICKS).clamp(0.0, 1.0);
        1.0 - smootherstep(s)
    }

    /// This blend's turn applied to `pose` at `tick` (its position curve is
    /// [`Blend::curve`]'s).
    fn applied_turn(&self, mut pose: Pose, tick: f64) -> Pose {
        let left = self.remaining_turn(tick);
        if left > 0.0 {
            pose.orientation =
                (DQuat::IDENTITY.slerp(self.turn, left) * pose.orientation).normalize();
        }
        pose
    }
}

/// The playback clock and the blends: feed it local time and the snapshots as they
/// arrive, draw at what [`Playback::sample`] gives. One per connection.
#[derive(Debug)]
pub struct Playback {
    /// Seconds a server tick (for the Hermite spans and run-ons).
    dt: f64,
    /// Local ticks elapsed, as told to [`Playback::advance`]: the arrival clock the
    /// jitter is measured on.
    local: f64,
    /// The server tick drawn at now.
    drawn: f64,
    /// The drawn clock's rate deviation from the local clock's (see [`MAX_DEV`]).
    dev: f64,
    /// Mean absolute spacing error of snapshot arrivals (ticks), RFC 3550 appendix
    /// A.8's estimator with its gain of 1/16 a snapshot.
    jitter: f64,
    /// The buffer currently waited for (ticks), at least [`MIN_DELAY`].
    delay: f64,
    /// The target drawn tick is this plus `local`: the newest snapshot's tick less
    /// the buffer, less the local tick it arrived at, smoothed per arrival.
    phase: Option<f64>,
    /// The newest snapshot tick seen, and when (local ticks) it arrived.
    last_newest: Option<u32>,
    last_arrival: Option<(f64, u32)>,
    /// Corrections being blended away, by entity.
    blends: BTreeMap<EntityId, Blend>,
}

impl Playback {
    /// A clock for a server ticking every `dt` seconds.
    pub fn new(dt: f64) -> Self {
        Self {
            dt,
            local: 0.0,
            drawn: 0.0,
            dev: 0.0,
            jitter: 0.0,
            delay: MIN_DELAY,
            phase: None,
            last_newest: None,
            last_arrival: None,
            blends: BTreeMap::new(),
        }
    }

    /// The buffer waited for now (ticks).
    pub fn delay(&self) -> f64 {
        self.delay
    }

    /// The arrival jitter measured now (ticks of spacing spread).
    pub fn jitter(&self) -> f64 {
        self.jitter
    }

    /// The drawn clock's rate deviation now (see the module constants).
    #[cfg(test)]
    pub(crate) fn rate_dev(&self) -> f64 {
        self.dev
    }

    /// `ticks` of local time passed, and whatever snapshots have arrived since:
    /// returns the server tick to draw at. The drawn tick never goes backwards here
    /// (a reset past [`RESET`] ticks of error excepted) and never steps: arrivals
    /// move the target, the rate-limited clock follows.
    pub fn advance(&mut self, ticks: f64, receiver: &Receiver) -> f64 {
        let ticks = ticks.max(0.0);
        self.local += ticks;
        let Some(newest) = receiver.newest().map(|s| s.tick) else {
            return self.drawn;
        };
        if self.last_newest.is_none() {
            self.drawn = f64::from(newest) - MIN_DELAY;
            self.phase = Some(self.drawn - self.local);
            self.last_newest = Some(newest);
            self.last_arrival = Some((self.local, newest));
            return self.drawn;
        }
        if Some(newest) != self.last_newest {
            self.on_arrival(receiver, newest);
        }
        let Some(phase) = self.phase else {
            return self.drawn;
        };
        let target = phase + self.local;
        // The error after this interval at the local clock's own rate: measuring it
        // before the interval instead would leave the drawn tick a tick ahead of
        // the target for good.
        let err = target - (self.drawn + ticks);
        if err.abs() > RESET {
            self.drawn = target;
            self.dev = 0.0;
            self.blends.clear();
        } else {
            let commanded = (err / DEV_TAU).clamp(-MAX_DEV, MAX_DEV);
            let step = DEV_SLEW * ticks;
            self.dev += (commanded - self.dev).clamp(-step, step);
            self.drawn += ticks * (1.0 + self.dev);
        }
        self.drawn
    }

    /// A newer snapshot is here: measure its spacing against the last arrival's,
    /// refit the buffer, blend what extrapolation owed, and take on an eighth of
    /// the phase it implies.
    fn on_arrival(&mut self, receiver: &Receiver, newest: u32) {
        if let Some((prev_local, prev_tick)) = self.last_arrival
            && newest > prev_tick
        {
            let spacing = (self.local - prev_local) - f64::from(newest - prev_tick);
            self.jitter += (spacing.abs() - self.jitter) / 16.0;
        }
        self.delay = (MIN_DELAY + JITTER_GAIN * self.jitter).clamp(MIN_DELAY, MAX_DELAY);
        self.reblend(receiver);
        let measured = f64::from(newest) - self.delay - self.local;
        let phase = self.phase.unwrap_or(measured);
        self.phase = Some(phase + PHASE_PER_SNAPSHOT * (measured - phase));
        self.last_newest = Some(newest);
        self.last_arrival = Some((self.local, newest));
    }

    /// Where the clock was extrapolating past the previous newest snapshot, the
    /// resumed interpolation there disagrees with where the body was drawn: the
    /// difference (in offset, velocity and acceleration at the drawn tick) becomes
    /// a new blend. Where it was interpolating, the resumed snapshots change
    /// nothing at the drawn tick and any blend simply carries on.
    fn reblend(&mut self, receiver: &Receiver) {
        let Some(old_tick) = self.last_newest else {
            return;
        };
        let at = self.drawn;
        if at <= f64::from(old_tick) {
            self.blends.retain(|_, b| at - b.at < BLEND_TICKS);
            return;
        }
        let Some(old_snapshot) = receiver.snapshots().find(|s| s.tick == old_tick) else {
            // The snapshot it ran on from has aged out of the kept history: the
            // correction cannot be reconstructed, so it is drawn as it comes.
            self.blends.clear();
            return;
        };
        let pure = sample_at_derivs(receiver, at, self.dt);
        let mut blends = BTreeMap::new();
        for (id, (new_pose, new_vel, new_accel)) in &pure {
            let Some(old_state) = old_snapshot.states.get(id) else {
                continue;
            };
            let (mut old_pose, mut old_vel, mut old_accel) =
                extrapolate_derivs(old_state, at - f64::from(old_tick), self.dt);
            if let Some(old) = self.blends.get(id) {
                let (correction, vel, accel) = old.curve(at);
                old_pose.position += correction;
                old_vel += vel;
                old_accel += accel;
                old_pose = old.applied_turn(old_pose, at);
            }
            let mut offset = old_pose.position - new_pose.position;
            let mut vel = old_vel - *new_vel;
            let mut accel = old_accel - *new_accel;
            if offset.length() > SNAP {
                (offset, vel, accel) = (DVec3::ZERO, DVec3::ZERO, DVec3::ZERO);
            }
            let mut turn = (old_pose.orientation * new_pose.orientation.conjugate()).normalize();
            if turn.angle_between(DQuat::IDENTITY) > SNAP_TURN {
                turn = DQuat::IDENTITY;
            }
            if offset != DVec3::ZERO
                || vel != DVec3::ZERO
                || accel != DVec3::ZERO
                || turn != DQuat::IDENTITY
            {
                blends.insert(
                    *id,
                    Blend {
                        offset,
                        vel,
                        accel,
                        turn,
                        at,
                    },
                );
            }
        }
        self.blends = blends;
    }
    /// Every entity's pose to draw now, at the drawn tick: interpolated between
    /// snapshots (run on past the newest), with blends applied.
    pub fn sample(&self, receiver: &Receiver) -> BTreeMap<EntityId, Pose> {
        let mut poses = sample_at(receiver, self.drawn, self.dt);
        for (id, blend) in &self.blends {
            if let Some(pose) = poses.get_mut(id) {
                pose.position += blend.curve(self.drawn).0;
                *pose = blend.applied_turn(*pose, self.drawn);
            }
        }
        poses
    }
}
