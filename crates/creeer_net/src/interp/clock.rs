//! The playback clock: the drawn tick, its rate-limited following of the snapshots as
//! they arrive, the buffer fitted to their jitter, and the blends that take an
//! extrapolation's place back when snapshots resume (the curve itself is in the
//! parent module).

use super::{
    BLEND_TICKS, DEV_SLEW, DEV_TAU, JITTER_GAIN, MAX_DELAY, MAX_DEV, MIN_DELAY, PHASE_PER_SNAPSHOT,
    Pose, RESET, extrapolate_derivs, sample_at, sample_at_derivs, smootherstep,
};

/// The most correction velocity a blend may add (m/s): a larger correction than
/// [`BLEND_TICKS`] at 1.875·|offset|/span allows gets a longer span instead of a pop.
const BLEND_VEL: f64 = 6.0;
/// The most correction acceleration a blend may add (m/s², about 2.5 g): likewise
/// through the quintic's curvature peaks (5.77·|offset|/span² from the offset,
/// 4·|velocity difference|/span from its slope).
const BLEND_ACCEL: f64 = 25.0;
/// The longest a blend ever takes (seconds): past this a correction is a session
/// restart in all but name, and the slide is merely bounded, not gentle.
const BLEND_MAX_SEC: f64 = 5.0;
use crate::entity::EntityId;
use crate::snapshot::Receiver;
use creeer_math::glam::{DQuat, DVec3};
use std::collections::BTreeMap;

/// A correction being blended away, anchored at tick [`Blend::at`]: there the drawn
/// body was [`Blend::offset`] past the interpolated one, moving [`Blend::vel`] (m a
/// tick) differently and accelerating [`Blend::accel`] (m a tick²) differently, and
/// turned by [`Blend::turn`] from it. The position correction follows the quintic
/// Hermite curve through those values to nothing (offset, velocity and acceleration
/// all zero) over [`Blend::span`], so the drawn body meets the resumed interpolation
/// with its velocity and acceleration intact: no step in any of them, at either
/// end. The turn follows the smootherstep down over the same span.
#[derive(Clone, Copy, Debug)]
struct Blend {
    offset: DVec3,
    vel: DVec3,
    accel: DVec3,
    turn: DQuat,
    at: f64,
    /// Span of the blend (ticks): at least [`BLEND_TICKS`], longer for a larger
    /// correction (see `Playback::blend_span`), so no correction pops.
    span: f64,
}

impl Blend {
    /// The quintic correction at `tick`, and its first two derivatives with respect
    /// to the tick (m and m a tick, m a tick²).
    fn curve(&self, tick: f64) -> (DVec3, DVec3, DVec3) {
        let s = ((tick - self.at) / self.span).clamp(0.0, 1.0);
        // Quintic Hermite basis (value, slope, curvature at s = 0; all zero at
        // s = 1) for the offset, the velocity difference scaled by the span, and
        // the acceleration difference scaled by its square. The curvature basis
        // ½s²(1−s)³ is the one whose second derivative also vanishes at s = 1.
        let (s2, s3) = (s * s, s * s * s);
        let (s4, s5) = (s2 * s2, s3 * s2);
        let h0 = 1.0 - 10.0 * s3 + 15.0 * s4 - 6.0 * s5;
        let h1 = s - 6.0 * s3 + 8.0 * s4 - 3.0 * s5;
        let h2 = 0.5 * (s2 - 3.0 * s3 + 3.0 * s4 - s5);
        let d0 = -30.0 * s2 + 60.0 * s3 - 30.0 * s4;
        let d1 = 1.0 - 18.0 * s2 + 32.0 * s3 - 15.0 * s4;
        let d2 = 0.5 * (2.0 * s - 9.0 * s2 + 12.0 * s3 - 5.0 * s4);
        let e0 = -60.0 * s + 180.0 * s2 - 120.0 * s3;
        let e1 = -36.0 * s + 96.0 * s2 - 60.0 * s3;
        let e2 = 1.0 - 9.0 * s + 18.0 * s2 - 10.0 * s3;
        let (m0, a0) = (self.vel * self.span, self.accel * self.span * self.span);
        (
            self.offset * h0 + m0 * h1 + a0 * h2,
            (self.offset * d0 + m0 * d1 + a0 * d2) / self.span,
            (self.offset * e0 + m0 * e1 + a0 * e2) / (self.span * self.span),
        )
    }

    /// What is left of the turn at `tick` (1 at `at`, 0 once blended away).
    fn remaining_turn(&self, tick: f64) -> f64 {
        let s = ((tick - self.at) / self.span).clamp(0.0, 1.0);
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
    /// The last three drawn pose maps, taken while the clock was extrapolating past
    /// the newest snapshot (oldest first): where the bodies were drawn, for the
    /// case where that snapshot has aged out of the receiver's history by the time
    /// snapshots resume.
    cache: Vec<(f64, BTreeMap<EntityId, Pose>)>,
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
            cache: Vec::new(),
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
            self.cache.clear();
        } else {
            let commanded = (err / DEV_TAU).clamp(-MAX_DEV, MAX_DEV);
            let step = DEV_SLEW * ticks;
            self.dev += (commanded - self.dev).clamp(-step, step);
            self.drawn += ticks * (1.0 + self.dev);
        }
        if self.drawn > f64::from(newest) {
            // Extrapolating: remember where the bodies are drawn, in case the
            // snapshot they run on from ages out of the kept history before the
            // next one arrives.
            let poses = self.sample(receiver);
            match self.cache.last_mut() {
                Some((tick, cached)) if (*tick - self.drawn).abs() < 1e-9 => *cached = poses,
                _ => {
                    self.cache.push((self.drawn, poses));
                    if self.cache.len() > 3 {
                        self.cache.remove(0);
                    }
                }
            }
        }
        self.drawn
    }

    /// How long a correction of `offset` (m) and velocity difference `vel` (m a
    /// tick) takes to blend away (ticks): at least [`BLEND_TICKS`], longer when the
    /// correction is larger, so its peak velocity stays within [`BLEND_VEL`] and
    /// its peak acceleration within [`BLEND_ACCEL`] (the quintic's basis peaks are
    /// 1.875, 5.77 and 4.0 for the offset's slope and curvature and the velocity
    /// difference's curvature), at most [`BLEND_MAX_SEC`].
    fn blend_span(&self, offset: DVec3, vel: DVec3) -> f64 {
        let (off, vel_sec) = (offset.length(), vel.length() / self.dt);
        let sec = (BLEND_TICKS * self.dt)
            .max(off / BLEND_VEL)
            .max((5.77 * off / BLEND_ACCEL).sqrt())
            .max(4.0 * vel_sec / BLEND_ACCEL)
            .min(BLEND_MAX_SEC);
        sec / self.dt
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
            self.blends.retain(|_, b| at - b.at < b.span);
            return;
        }
        let old_snapshot = receiver.snapshots().find(|s| s.tick == old_tick);
        let pure = sample_at_derivs(receiver, at, self.dt);
        let mut blends = BTreeMap::new();
        for (id, (new_pose, new_vel, new_accel)) in &pure {
            // Where the body was drawn at `at`, with its velocity and acceleration
            // there: run on from the previous newest snapshot when it is still
            // kept, else read off the poses cached while extrapolating (the
            // snapshot aged out during a long stall; velocities are then finite
            // differences of the cache, accelerations of three points).
            let drawn = match old_snapshot.and_then(|s| s.states.get(id)) {
                Some(state) => {
                    let (mut pose, mut vel, mut accel) =
                        extrapolate_derivs(state, at - f64::from(old_tick), self.dt);
                    if let Some(old) = self.blends.get(id) {
                        let (correction, curve_vel, curve_accel) = old.curve(at);
                        pose.position += correction;
                        vel += curve_vel;
                        accel += curve_accel;
                        pose = old.applied_turn(pose, at);
                    }
                    Some((pose, vel, accel))
                }
                None => self.cached_drawn(*id, at),
            };
            let Some((old_pose, old_vel, old_accel)) = drawn else {
                continue;
            };
            let offset = old_pose.position - new_pose.position;
            let vel = old_vel - *new_vel;
            let accel = old_accel - *new_accel;
            let turn = (old_pose.orientation * new_pose.orientation.conjugate()).normalize();
            if offset != DVec3::ZERO
                || vel != DVec3::ZERO
                || accel != DVec3::ZERO
                || turn != DQuat::IDENTITY
            {
                let span = self.blend_span(offset, vel);
                blends.insert(
                    *id,
                    Blend {
                        offset,
                        vel,
                        accel,
                        turn,
                        at,
                        span,
                    },
                );
            }
        }
        self.blends = blends;
    }

    /// Where entity `id` was drawn at tick `at`, from the cached poses: the pose
    /// itself, and velocity/acceleration as finite differences of the cache
    /// (none past an entry that lacks the entity, acceleration past two entries).
    fn cached_drawn(&self, id: EntityId, at: f64) -> Option<(Pose, DVec3, DVec3)> {
        let new = self.cache.last()?;
        if (new.0 - at).abs() > 1e-9 {
            return None;
        }
        let pose = *new.1.get(&id)?;
        let before = |back: usize| self.cache.get(self.cache.len() - 1 - back);
        let vel_of = |a: &(f64, BTreeMap<EntityId, Pose>), b: &(f64, BTreeMap<EntityId, Pose>)| {
            a.1.get(&id)
                .zip(b.1.get(&id))
                .map(|(pa, pb)| (pa.position - pb.position) / (a.0 - b.0))
        };
        let vel = before(1)
            .and_then(|prev| vel_of(new, prev))
            .unwrap_or_default();
        let accel = match (before(1), before(2)) {
            (Some(mid), Some(old)) => match (vel_of(new, mid), vel_of(mid, old)) {
                (Some(v1), Some(v2)) => 2.0 * (v1 - v2) / ((new.0 - mid.0) + (mid.0 - old.0)),
                _ => DVec3::ZERO,
            },
            _ => DVec3::ZERO,
        };
        Some((pose, vel, accel))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The quintic correction meets its conditions at both ends, numerically: at
    /// the anchor it is the offset, velocity and acceleration differences; at the
    /// span's end all three are zero — in particular the acceleration, whose basis
    /// once returned the full acceleration difference there.
    #[test]
    fn the_blend_curve_is_c2_at_both_ends() {
        let blend = Blend {
            offset: DVec3::new(0.4, -1.2, 2.0),
            vel: DVec3::new(0.03, 0.05, -0.02),
            accel: DVec3::new(0.001, -0.004, 0.002),
            turn: DQuat::IDENTITY,
            at: 10.0,
            span: 24.0,
        };
        let (offset, vel, accel) = blend.curve(10.0);
        assert!((offset - blend.offset).length() < 1e-12, "{offset:?}");
        assert!((vel - blend.vel).length() < 1e-12, "{vel:?}");
        assert!((accel - blend.accel).length() < 1e-12, "{accel:?}");
        let (offset, vel, accel) = blend.curve(34.0);
        assert!(offset.length() < 1e-12, "{offset:?}");
        assert!(vel.length() < 1e-12, "{vel:?}");
        assert!(accel.length() < 1e-12, "{accel:?}");
        // The reviewer's case on its own: a pure acceleration difference ends at
        // zero acceleration, not at itself.
        let pure_accel = Blend {
            accel: DVec3::new(0.0, -1.0, 0.0),
            ..blend
        };
        let (_, _, accel) = pure_accel.curve(10.0 + pure_accel.span);
        assert!(accel.length() < 1e-12, "{accel:?}");
    }
}
