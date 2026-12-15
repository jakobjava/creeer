//! The major bodies' trajectories: integrated together (mutual gravity plus pushes) and
//! stored step by step, so any part of the simulation can ask where a body is at any time
//! in the covered span (ADR-0007).
//!
//! The stored span is the **truth up to now and the forecast after it**. Test particles
//! (ships, small asteroids) are propagated against it; the map view draws predictions from
//! it. A new push makes the forecast after its start wrong: the samples after it are dropped
//! and the bodies are integrated again from there, starting from a stored state with its
//! Kahan compensation, so nothing is lost by stopping and restarting.
//!
//! All bodies share the integrator's steps, so one binary search finds the interval for all
//! of them. Between samples, positions come from the step's own fitted acceleration
//! polynomial ([`Segment`]): the integrator's trajectory itself, not an interpolation of it
//! (quintic Hermite interpolation between the samples was tried first; with steps of T/36
//! it was off by up to 27 m on the Moon's orbit). At push edges two samples share one time
//! (the acceleration jumps).

mod store;
#[cfg(test)]
mod tests;

use crate::body::Body;
use crate::majors::{self, MajorForces, Push};
use crate::radau::{Radau, RadauError, Segment};
use creeer_math::glam::DVec3;

/// Why an ephemeris was refused, at construction or while extending it: coincident bodies
/// (a zero shortest-pair timescale with singular gravity), a non-finite state, or an
/// integration step that cannot advance time. Naming the refusal is the contract (audit
/// B2): where a zero first step was silently accepted, `extend_to` spun forever appending
/// samples at one time until the process ran out of memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EphemerisError(pub String);

impl std::fmt::Display for EphemerisError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EphemerisError {}

impl From<RadauError> for EphemerisError {
    fn from(e: RadauError) -> Self {
        Self(e.0)
    }
}

/// Major bodies, their integrator and their stored trajectories.
#[derive(Clone, Debug)]
pub struct Ephemeris {
    bodies: Vec<Body>,
    radau: Radau,
    pushes: Vec<Push>,
    times: Vec<f64>,
    /// `times.len()` rows of `bodies.len()` samples.
    /// Each body's state at the sample with the fit of the step that starts there (zero
    /// until that step is taken).
    samples: Vec<Segment>,
}

impl Ephemeris {
    /// Bodies with positions `x` and velocities `v` (inertial, m and m/s) at time `t0`.
    ///
    /// # Panics
    /// If the bodies are refused: see [`try_new`](Self::try_new). Two centres at the same
    /// point give a zero shortest-pair timescale and singular gravity, and are refused
    /// here rather than hanging the first [`extend_to`](Self::extend_to) (audit B2).
    pub fn new(bodies: Vec<Body>, x: Vec<DVec3>, v: Vec<DVec3>, t0: f64) -> Self {
        Self::try_new(bodies, x, v, t0).expect("Ephemeris::new")
    }

    /// [`new`](Self::new) as a refusal: `Err` naming the degenerate input instead of a panic.
    pub fn try_new(
        bodies: Vec<Body>,
        x: Vec<DVec3>,
        v: Vec<DVec3>,
        t0: f64,
    ) -> Result<Self, EphemerisError> {
        if bodies.is_empty() {
            return Err(EphemerisError("at least one body".into()));
        }
        if bodies.len() != x.len() || bodies.len() != v.len() {
            return Err(EphemerisError(
                "one position and velocity per body: the counts differ".into(),
            ));
        }
        if !t0.is_finite() {
            return Err(EphemerisError(format!("time {t0} s is not finite")));
        }
        for (body, (xi, vi)) in bodies.iter().zip(x.iter().zip(&v)) {
            if !xi.is_finite() || !vi.is_finite() || !body.mu.is_finite() || body.mu < 0.0 {
                return Err(EphemerisError(format!(
                    "body {} has a non-finite state or gravitational parameter",
                    body.name
                )));
            }
        }
        // First step: a hundredth of the shortest free-fall time between two bodies.
        let mut shortest = f64::INFINITY;
        for i in 0..x.len() {
            for j in i + 1..x.len() {
                let d = x[j] - x[i];
                if !d.is_finite() {
                    return Err(EphemerisError(format!(
                        "bodies {} and {} have a non-finite separation",
                        bodies[i].name, bodies[j].name
                    )));
                }
                let r = d.length();
                #[allow(clippy::float_cmp)] // coincident centres are exactly zero apart
                if r == 0.0 {
                    return Err(EphemerisError(format!(
                        "coincident bodies {} and {} at the same point: the shortest pair \
                         timescale is zero and gravity is singular there",
                        bodies[i].name, bodies[j].name
                    )));
                }
                let mu = bodies[i].mu + bodies[j].mu;
                if mu > 0.0 {
                    shortest = shortest.min((r * r * r / mu).sqrt());
                }
            }
        }
        #[allow(clippy::float_cmp)] // a zero timescale is the refused value, tested exactly
        if shortest == 0.0 {
            return Err(EphemerisError(
                "zero shortest-pair timescale: a separation underflows the first step to 0 s"
                    .into(),
            ));
        }
        let dt = if shortest.is_finite() {
            0.01 * shortest
        } else {
            3600.0
        };
        #[allow(clippy::float_cmp)] // a zero first step can never advance time
        if dt == 0.0 {
            return Err(EphemerisError(
                "zero shortest-pair timescale: a separation underflows the first step to 0 s"
                    .into(),
            ));
        }
        let mut this = Self {
            radau: Radau::try_new(t0, x, v, dt)?,
            bodies,
            pushes: Vec::new(),
            times: Vec::new(),
            samples: Vec::new(),
        };
        this.try_record(false)?;
        Ok(this)
    }

    /// The bodies.
    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// Number of bodies.
    pub fn len(&self) -> usize {
        self.bodies.len()
    }

    /// Whether there are no bodies (never: construction needs one).
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    /// First time covered (s).
    pub fn start(&self) -> f64 {
        self.times[0]
    }

    /// Last time covered (s).
    pub fn end(&self) -> f64 {
        *self.times.last().expect("never empty")
    }

    /// Number of stored sample times.
    pub fn sample_count(&self) -> usize {
        self.times.len()
    }

    /// Force evaluations so far (for benchmarks).
    pub fn evaluations(&self) -> u64 {
        self.radau.evaluations
    }

    /// The pushes known so far.
    pub fn pushes(&self) -> &[Push] {
        &self.pushes
    }

    /// Integrates until the stored span reaches `t`.
    ///
    /// # Panics
    /// If extending is refused: see [`try_extend_to`](Self::try_extend_to).
    pub fn extend_to(&mut self, t: f64) {
        self.try_extend_to(t).expect("Ephemeris::extend_to")
    }

    /// [`extend_to`](Self::extend_to) as a refusal. `Err` when the target time is not
    /// finite, when a step is refused by the integrator, when a step takes no time (the
    /// old zero-step spin, audit B2), or when a sample's acceleration is not finite. A
    /// positive step below the spacing of the current time leaves the stored span's last
    /// time unchanged for one iteration but is still progress (the compensated state
    /// moves, and the step size either grows back out of the rounding zone or shrinks to
    /// an exact zero, which is refused): that is the loop's backstop, so no iteration
    /// bound that a long legitimate integration could hit is needed. On `Err` the span
    /// may have grown part-way; discard or keep the covered part, but do not retry.
    pub fn try_extend_to(&mut self, t: f64) -> Result<(), EphemerisError> {
        if !t.is_finite() {
            return Err(EphemerisError(format!(
                "cannot extend the ephemeris to {t} s: the target time must be finite"
            )));
        }
        let n = self.len();
        while self.end() < t {
            let previous = self.end();
            let edge = majors::next_edge(&self.pushes, self.radau.t).unwrap_or(f64::INFINITY);
            let mut forces = MajorForces {
                bodies: &self.bodies,
                pushes: &self.pushes,
                left: false,
            };
            let taken = self.radau.try_step(&mut forces, edge)?;
            #[allow(clippy::float_cmp)] // an exact zero step is the refused spin
            if taken == 0.0 {
                return Err(EphemerisError(format!(
                    "integration made no progress at {previous} s toward {t} s (a zero step)"
                )));
            }
            // The step started at the last sample: store its fit there.
            let row = self.times.len() - 1;
            for i in 0..n {
                self.samples[row * n + i].b = *self.radau.last_fit(i);
            }
            #[allow(clippy::float_cmp)] // the step was cut to end exactly there
            if self.radau.t == edge {
                // The acceleration jumps here: the interval before ends with the old one.
                self.try_record(true)?;
            }
            self.try_record(false)?;
        }
        Ok(())
    }

    /// The integrator's velocity of `body` at the last sample, with its Kahan compensation
    /// (true velocity = v − compensation).
    pub fn velocity_with_compensation(&self, body: usize) -> (DVec3, DVec3) {
        (self.radau.v[body], self.radau.compensation(body).1)
    }

    /// Forgets samples before `t` (keeping the interval that contains it).
    pub fn forget_before(&mut self, t: f64) {
        let k = self.times.partition_point(|&s| s <= t).saturating_sub(1);
        if k > 0 {
            self.times.drain(..k);
            self.samples.drain(..k * self.len());
            let start = self.start();
            self.pushes.retain(|p| p.end >= start);
        }
    }

    /// The step containing `t`: its first sample index, length (0 at the very end) and the
    /// fraction s ∈ [0, 1].
    ///
    /// # Panics
    /// If `t` is outside the stored span.
    fn locate(&self, t: f64) -> (usize, f64, f64) {
        assert!(
            t >= self.start() && t <= self.end(),
            "time {t} outside the ephemeris [{}, {}]",
            self.start(),
            self.end()
        );
        let last = self.times.len() - 1;
        #[allow(clippy::float_cmp)] // the very last sample, not a close time
        if t == self.end() {
            return (last, 0.0, 0.0);
        }
        // The last sample at or before t (never the very last one: t < end).
        let k = self.times.partition_point(|&s| s <= t) - 1;
        let (t0, t1) = (self.times[k], self.times[k + 1]);
        (k, t1 - t0, (t - t0) / (t1 - t0))
    }

    /// Position of `body` at time `t` (inside the stored span).
    pub fn position(&self, body: usize, t: f64) -> DVec3 {
        let (k, dt, s) = self.locate(t);
        let segment = &self.samples[k * self.len() + body];
        if dt == 0.0 {
            return segment.x;
        }
        segment.position(dt, s)
    }

    /// Position and velocity of `body` at time `t` (inside the stored span).
    pub fn state(&self, body: usize, t: f64) -> (DVec3, DVec3) {
        let (k, dt, s) = self.locate(t);
        let segment = &self.samples[k * self.len() + body];
        if dt == 0.0 {
            return (segment.x, segment.v);
        }
        segment.state(dt, s)
    }

    /// Positions of all bodies at time `t` into `out`.
    pub fn positions(&self, t: f64, out: &mut [DVec3]) {
        let (k, dt, s) = self.locate(t);
        let n = self.len();
        for (segment, out) in self.samples[k * n..(k + 1) * n].iter().zip(out) {
            *out = if dt == 0.0 {
                segment.x
            } else {
                segment.position(dt, s)
            };
        }
    }

    /// Total energy of the bodies at the last sample (J), without the work of pushes.
    pub fn energy(&self) -> f64 {
        majors::energy(&self.bodies, &self.radau.x, &self.radau.v)
    }

    /// Total momentum at the last sample (kg·m/s).
    pub fn momentum(&self) -> DVec3 {
        majors::momentum(&self.bodies, &self.radau.v)
    }

    /// Total angular momentum at the last sample (kg·m²/s).
    pub fn angular_momentum(&self) -> DVec3 {
        majors::angular_momentum(&self.bodies, &self.radau.x, &self.radau.v)
    }
}
