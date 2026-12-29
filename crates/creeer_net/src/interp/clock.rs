//! The playback clock: the drawn tick, its rate-limited following of the snapshots as
//! they arrive, the buffer fitted to their jitter, and the blends that take an
//! extrapolation's place back when snapshots resume (the curve itself is in
//! `easing.rs`).

use crate::entity::EntityId;
use crate::snapshot::Receiver;
use creeer_math::glam::{DQuat, DVec3};
use std::collections::BTreeMap;

use super::{
    BLEND_TICKS, DEV_SLEW, DEV_TAU, JITTER_GAIN, MAX_DELAY, MAX_DEV, MIN_DELAY, PHASE_PER_SNAPSHOT,
    Pose, RESET, easing::Blend, extrapolate_derivs, sample_at, sample_at_derivs,
};

/// The most correction velocity a blend may add (m/s): a larger correction than
/// [`BLEND_TICKS`] at 1.875·|offset|/span allows gets a longer span instead of a pop.
const BLEND_VEL: f64 = 6.0;
/// The most acceleration (m/s², about 2.5 g): likewise through its 5.77·|offset|/span².
const BLEND_ACCEL: f64 = 25.0;
/// The longest a blend ever takes (seconds): past this a correction is a session
/// restart in all but name, and the slide is merely bounded, not gentle.
const BLEND_MAX_SEC: f64 = 5.0;
/// The ticks a velocity difference is eased out over, for each that was guessed, and the fewest
/// (at most [`BLEND_TICKS`]); an acceleration difference takes half that. A guess of a tick that
/// is off by a hand's uneven steps is gone before the next. (Over the offset's span, up to 5 s,
/// they threw the tool in the hand up to 130 m off; ADR-0139.)
const QUICK_GAIN: f64 = 2.0;
const QUICK_LEAST: f64 = 4.0;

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
    /// What is never guessed ([`Playback::knows`]).
    known: Vec<EntityId>,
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
            known: Vec::new(),
            blends: BTreeMap::new(),
            cache: Vec::new(),
        }
    }

    /// What the client itself moves on from the newest snapshot, as `ids`: past it these stay
    /// where it has them, neither run on nor blended.
    pub fn knows(&mut self, ids: Vec<EntityId>) {
        self.known = ids;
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

    /// How long a correction of `offset` (m) takes to blend away (ticks): at least
    /// [`BLEND_TICKS`], longer when the correction is larger, so its peak velocity stays within [`BLEND_VEL`] and
    /// its peak acceleration within [`BLEND_ACCEL`] (the quintic's basis peaks are
    /// 1.875 and 5.77 for its slope and curvature), at most [`BLEND_MAX_SEC`].
    fn blend_span(&self, offset: DVec3) -> f64 {
        let off = offset.length();
        let sec = (BLEND_TICKS * self.dt)
            .max(off / BLEND_VEL)
            .max((5.77 * off / BLEND_ACCEL).sqrt())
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
        let past = QUICK_GAIN * (at - f64::from(old_tick));
        let mut blends = BTreeMap::new();
        for (id, (new_pose, new_vel, new_accel)) in &pure {
            if self.known.contains(id) {
                blends.extend(self.blends.get(id).map(|b| (*id, *b)));
                continue;
            }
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
                let span = self.blend_span(offset);
                let left = (self.blends.get(id)).map_or(0.0, |b| b.quick - (at - b.at));
                let quick = past.max(left).clamp(QUICK_LEAST, BLEND_TICKS);
                blends.insert(
                    *id,
                    Blend {
                        offset,
                        vel,
                        accel,
                        turn,
                        at,
                        span,
                        quick,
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
        if let Some(newest) = receiver.newest()
            && self.drawn > f64::from(newest.tick)
        {
            let stay = (self.known.iter()).filter_map(|id| Some((*id, newest.states.get(id)?)));
            poses.extend(stay.map(|(id, state)| (id, super::pose(state))));
        }
        for (id, blend) in &self.blends {
            if let Some(pose) = poses.get_mut(id) {
                pose.position += blend.curve(self.drawn).0;
                *pose = blend.applied_turn(*pose, self.drawn);
            }
        }
        poses
    }
}
