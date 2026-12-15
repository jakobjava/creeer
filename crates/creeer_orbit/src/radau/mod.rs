//! IAS15: an adaptive 15th-order Gauss–Radau integrator for gravitating particles
//! (Everhart 1985; Rein & Spiegel 2015, MNRAS 446, 1424; step control after Pham, Rein &
//! Spiegel 2024, OJAp 7).
//!
//! Every step fits the acceleration over the step with a polynomial of degree 7 through
//! eight substeps (the Gauss–Radau nodes), iterating predictor and corrector until the fit
//! stops changing, then integrates the polynomial exactly. Its errors stay below the
//! rounding of f64 at the default ε = 10⁻⁹, so energy errors grow only like a random walk of
//! rounding (Brouwer's law) — no secular drift, without needing a symplectic splitting.
//! Close encounters (an asteroid grazing a moon) are resolved by shrinking the step;
//! symplectic Wisdom–Holman maps would fail there (ADR-0007).
//!
//! Positions and velocities are summed with Kahan compensation, so increments far below the
//! last bit of a planet's coordinates (a thruster pushing a moon) accumulate exactly instead
//! of being rounded away.

pub mod coeffs;
mod fit;
mod segment;
#[cfg(test)]
mod tests;

use creeer_math::glam::DVec3;
pub use segment::Segment;

/// Accelerations of all particles of a system.
pub trait Forces {
    /// Writes the acceleration of every particle at time `t` (s) for positions `x` and
    /// velocities `v` into `a`.
    fn accelerations(&mut self, t: f64, x: &[DVec3], v: &[DVec3], a: &mut [DVec3]);

    /// Whether the accelerations depend on the velocities (then they are predicted at every
    /// substep, which costs a little).
    fn needs_velocities(&self) -> bool {
        false
    }
}

/// Accuracy parameter: the step is (ε·7!)^{1/7} ≈ 0.175 of the shortest dynamical time.
pub const DEFAULT_EPSILON: f64 = 1e-9;
/// A step is redone when the next one would be shorter than this fraction of it.
const SAFETY: f64 = 0.25;
/// Most predictor–corrector iterations per step.
const MAX_ITERATIONS: usize = 12;
/// Most redone attempts of one step (each at most a quarter of the last: 4⁶⁴ ≈ 10³⁸). Only
/// reached by a degenerate system (two point masses on top of each other).
const MAX_REJECTIONS: usize = 64;
/// A fit stretched over a step more than this many times as long is no prediction at all
/// (the coefficients of a very short step are rounding noise, and the stretch multiplies
/// bₘ by q^{m+1}): start the fit from zero instead.
const MAX_STRETCH: f64 = 1.0 / SAFETY;

/// Polynomial coefficients of one particle's acceleration over a step: a(h) = a₀ + Σ bₘ·h^{m+1}.
pub type Poly = [DVec3; 7];

/// Why an integrator was refused, at construction or mid-step: a step that is not positive
/// and finite, a non-finite state or acceleration, or a step that cannot advance time.
/// Naming the refusal is the contract (audit B2): where `dt = 0` was silently accepted,
/// integration spun forever recording nothing, so callers could not tell a hang from work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadauError(pub String);

impl std::fmt::Display for RadauError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RadauError {}

/// The integrator's state: particles, the current step size and the fit carried between
/// steps.
#[derive(Clone, Debug)]
pub struct Radau {
    /// Time (s).
    pub t: f64,
    /// Positions (m).
    pub x: Vec<DVec3>,
    /// Velocities (m/s).
    pub v: Vec<DVec3>,
    /// Kahan compensations of x and v (true value = stored − compensation).
    comp_x: Vec<DVec3>,
    comp_v: Vec<DVec3>,
    /// Accelerations at `t` (valid while `fresh`).
    a0: Vec<DVec3>,
    fresh: bool,
    b: Vec<Poly>,
    g: Vec<Poly>,
    /// The prediction b started the last step from (refines the next prediction).
    e: Vec<Poly>,
    /// The converged fit of the last finished step (its dense output).
    last: Vec<Poly>,
    /// The step length b and e are scaled for (s).
    fitted_dt: f64,
    /// Step size to try next (s).
    pub dt: f64,
    /// Accuracy parameter.
    pub epsilon: f64,
    /// Shortest step: accepted even if the error control asks for less (s).
    pub min_dt: f64,
    /// Force evaluations so far (for benchmarks).
    pub evaluations: u64,
    scratch_x: Vec<DVec3>,
    scratch_v: Vec<DVec3>,
    scratch_a: Vec<DVec3>,
}

impl Radau {
    /// Particles at time `t` with a first step to try of `dt` seconds.
    ///
    /// # Panics
    /// If `dt` is not positive and finite, the state is not finite, or there is not one
    /// velocity per position: see [`try_new`](Self::try_new) for the named refusal. A zero
    /// step can never advance time, so accepting it would hang the caller (audit B2).
    pub fn new(t: f64, x: Vec<DVec3>, v: Vec<DVec3>, dt: f64) -> Self {
        Self::try_new(t, x, v, dt).expect("Radau::new")
    }

    /// [`new`](Self::new) as a refusal: `Err` naming the offending input instead of a panic.
    pub fn try_new(t: f64, x: Vec<DVec3>, v: Vec<DVec3>, dt: f64) -> Result<Self, RadauError> {
        if x.len() != v.len() {
            return Err(RadauError(
                "one velocity per position: the counts of positions and velocities differ".into(),
            ));
        }
        if !t.is_finite() {
            return Err(RadauError(format!("time {t} s is not finite")));
        }
        #[allow(clippy::float_cmp)] // zero is the refused value, tested exactly
        if !dt.is_finite() || dt <= 0.0 {
            return Err(RadauError(format!(
                "step dt must be positive and finite, got {dt} s: a zero step can never advance time"
            )));
        }
        if x.iter().chain(&v).any(|s| !s.is_finite()) {
            return Err(RadauError("positions and velocities must be finite".into()));
        }
        let n = x.len();
        Ok(Self {
            t,
            x,
            v,
            comp_x: vec![DVec3::ZERO; n],
            comp_v: vec![DVec3::ZERO; n],
            a0: vec![DVec3::ZERO; n],
            fresh: false,
            b: vec![[DVec3::ZERO; 7]; n],
            g: vec![[DVec3::ZERO; 7]; n],
            e: vec![[DVec3::ZERO; 7]; n],
            last: vec![[DVec3::ZERO; 7]; n],
            fitted_dt: dt,
            dt,
            epsilon: DEFAULT_EPSILON,
            min_dt: 0.0,
            evaluations: 0,
            scratch_x: vec![DVec3::ZERO; n],
            scratch_v: vec![DVec3::ZERO; n],
            scratch_a: vec![DVec3::ZERO; n],
        })
    }

    /// Number of particles.
    pub fn len(&self) -> usize {
        self.x.len()
    }

    /// Whether there are no particles.
    pub fn is_empty(&self) -> bool {
        self.x.is_empty()
    }

    /// Replaces a particle's state (a kick, a collision): forgets the fitted accelerations.
    pub fn set_state(&mut self, i: usize, x: DVec3, v: DVec3) {
        self.x[i] = x;
        self.v[i] = v;
        self.comp_x[i] = DVec3::ZERO;
        self.comp_v[i] = DVec3::ZERO;
        self.reset();
    }

    /// The fitted acceleration polynomial of the last finished step of particle `i`: with
    /// the state at its start it gives the motion anywhere inside the step ([`Segment`]).
    pub fn last_fit(&self, i: usize) -> &Poly {
        &self.last[i]
    }

    /// Kahan compensations of particle `i`'s position and velocity: with them, a state can be
    /// stored and restored without losing the increments below the last bit.
    pub fn compensation(&self, i: usize) -> (DVec3, DVec3) {
        (self.comp_x[i], self.comp_v[i])
    }

    /// Puts every particle back into a stored state at time `t`: (x, v, compensation of x,
    /// compensation of v) per particle.
    pub fn restore(&mut self, t: f64, states: impl IntoIterator<Item = [DVec3; 4]>) {
        let mut count = 0;
        for (i, [x, v, cx, cv]) in states.into_iter().enumerate() {
            self.x[i] = x;
            self.v[i] = v;
            self.comp_x[i] = cx;
            self.comp_v[i] = cv;
            count += 1;
        }
        assert_eq!(count, self.len(), "one state per particle");
        self.t = t;
        self.reset();
    }

    /// Forgets the fitted accelerations: call when the forces change discontinuously.
    pub fn reset(&mut self) {
        self.fresh = false;
        for p in self.b.iter_mut().chain(&mut self.g).chain(&mut self.e) {
            *p = [DVec3::ZERO; 7];
        }
    }

    /// The accelerations at the current time.
    pub fn accelerations(&mut self, forces: &mut impl Forces) -> &[DVec3] {
        self.ensure_a0(forces);
        &self.a0
    }

    fn ensure_a0(&mut self, forces: &mut impl Forces) {
        if !self.fresh {
            forces.accelerations(self.t, &self.x, &self.v, &mut self.a0);
            self.evaluations += 1;
            self.fresh = true;
        }
    }

    /// Advances by one step, ending exactly at time `until` if the error control would go
    /// further (pass `f64::INFINITY` for a free step). Returns the step taken (s).
    ///
    /// # Panics
    /// If the step is refused: see [`try_step`](Self::try_step).
    pub fn step(&mut self, forces: &mut impl Forces, until: f64) -> f64 {
        self.try_step(forces, until).expect("Radau::step")
    }

    /// [`step`](Self::step) as a refusal. `Err` when the step cannot advance time (a zero
    /// or non-finite step, or a step size that underflows to zero), when the
    /// end time is before now, or when an acceleration or fitted coefficient is not finite
    /// (singular gravity at zero separation manufactures those; they must never be
    /// committed into the state). On `Err` the integrator may have advanced part-way:
    /// discard it rather than continuing.
    pub fn try_step(&mut self, forces: &mut impl Forces, until: f64) -> Result<f64, RadauError> {
        if until.is_nan() || until < self.t {
            return Err(RadauError(format!(
                "step end {until} s is not at or after the current time {} s",
                self.t
            )));
        }
        #[allow(clippy::float_cmp)] // exactly now: nothing to advance
        if until == self.t {
            return Ok(0.0);
        }
        self.ensure_a0(forces);
        if self.a0.iter().any(|a| !a.is_finite()) {
            return Err(RadauError(
                "non-finite acceleration at the current state: refusing to advance \
                 (singular gravity, for instance from coincident bodies, manufactures these)"
                    .into(),
            ));
        }
        let natural = self.dt;
        let mut rejections = 0;
        loop {
            let clipped = self.dt >= until - self.t;
            let dt = if clipped { until - self.t } else { self.dt };
            if !dt.is_finite() || dt <= 0.0 {
                return Err(RadauError(format!(
                    "step dt must be positive and finite, got {dt} s: a zero step can never advance time"
                )));
            }
            #[allow(clippy::float_cmp)] // any other length needs the rescale
            if dt != self.fitted_dt {
                self.rescale_fit(dt / self.fitted_dt);
                self.fitted_dt = dt;
            }
            self.converge(forces, dt);
            if self.b.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
                return Err(RadauError(
                    "non-finite fitted acceleration over the step: refusing to commit it \
                     (singular gravity, for instance from coincident bodies, manufactures these)"
                        .into(),
                ));
            }
            let dt_new = self.next_step(dt);
            if dt_new.is_nan() || dt_new <= 0.0 {
                if self.min_dt > 0.0 && dt > self.min_dt && rejections < MAX_REJECTIONS {
                    self.dt = self.min_dt;
                    rejections += 1;
                    continue;
                }
                return Err(RadauError(format!(
                    "the step-size control asked for {dt_new} s: the step underflowed, \
                     which only a singular encounter (coincident bodies) produces"
                )));
            }
            if dt_new < SAFETY * dt && dt > self.min_dt && rejections < MAX_REJECTIONS {
                // Too coarse: redo with the shorter step.
                self.dt = dt_new.max(self.min_dt);
                rejections += 1;
                continue;
            }
            // Grow by at most 1/SAFETY over the natural step (a step cut short by `until`
            // does not hold the following ones back).
            self.finish(dt, dt_new.min(natural.max(dt) / SAFETY), clipped);
            if clipped {
                self.t = until; // exactly, whatever t + dt rounded to
            }
            // A positive step below the spacing of `t` leaves `t` unchanged in f64 but is
            // still a real step: the compensated state moves, and the next step size either
            // grows back out of the rounding zone or shrinks to an exact zero, which the
            // checks above refuse. So exact zero, not `t` unchanged, is the failure here.
            forces.accelerations(self.t, &self.x, &self.v, &mut self.a0);
            self.evaluations += 1;
            self.fresh = true;
            if self.a0.iter().any(|a| !a.is_finite()) {
                return Err(RadauError(
                    "non-finite acceleration at the new state: refusing to report the step \
                     (singular gravity, for instance from coincident bodies, manufactures these)"
                        .into(),
                ));
            }
            return Ok(dt);
        }
    }

    /// Integrates until `t_end`, calling `each` after every step.
    ///
    /// # Panics
    /// If any step is refused: see [`try_integrate_to`](Self::try_integrate_to).
    pub fn integrate_to(&mut self, forces: &mut impl Forces, t_end: f64, each: impl FnMut(&Self)) {
        self.try_integrate_to(forces, t_end, each)
            .expect("Radau::integrate_to");
    }

    /// [`integrate_to`](Self::integrate_to) as a refusal. A step that takes no time
    /// towards `t_end` (for instance a first step of `dt = 0`) is an `Err` on the first
    /// iteration instead of a loop that never ends (audit B2).
    pub fn try_integrate_to(
        &mut self,
        forces: &mut impl Forces,
        t_end: f64,
        mut each: impl FnMut(&Self),
    ) -> Result<(), RadauError> {
        if !t_end.is_finite() {
            return Err(RadauError(format!(
                "integration end {t_end} s is not finite"
            )));
        }
        while self.t < t_end {
            let taken = self.try_step(forces, t_end)?;
            #[allow(clippy::float_cmp)] // a step that took no time cannot be progress
            if taken == 0.0 {
                return Err(RadauError(format!(
                    "step dt must be positive and finite, got 0 s at {} s toward {t_end} s",
                    self.t
                )));
            }
            each(self);
        }
        Ok(())
    }
}

/// Kahan-compensated `sum += increment` (true sum = sum − compensation).
#[inline]
fn kahan(sum: &mut DVec3, compensation: &mut DVec3, increment: DVec3) {
    let y = increment - *compensation;
    let t = *sum + y;
    *compensation = (t - *sum) - y;
    *sum = t;
}
