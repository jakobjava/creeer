//! The fitted acceleration polynomials: step-size control, rescaling, the conversion
//! between the Newton and power bases, and running one step's predictor–corrector,
//! prediction and commit.

use super::coeffs::{H, binomial, coefficients};
use super::segment::{position_increment, velocity_increment};
use super::{Forces, MAX_ITERATIONS, MAX_STRETCH, Radau, SAFETY, kahan};

/// 1/((m+2)(m+3)): position weights of bₘ.
pub(super) const X_WEIGHT: [f64; 7] = [
    1.0 / 6.0,
    1.0 / 12.0,
    1.0 / 20.0,
    1.0 / 30.0,
    1.0 / 42.0,
    1.0 / 56.0,
    1.0 / 72.0,
];
/// 1/(m+2): velocity weights of bₘ.
pub(super) const V_WEIGHT: [f64; 7] = [
    1.0 / 2.0,
    1.0 / 3.0,
    1.0 / 4.0,
    1.0 / 5.0,
    1.0 / 6.0,
    1.0 / 7.0,
    1.0 / 8.0,
];
use creeer_math::det;
use creeer_math::glam::DVec3;

impl Radau {
    /// The step size the fit asks for next (Pham, Rein & Spiegel 2024): the shortest
    /// dynamical time τ² = 2|a|²/(|ȧ|² + |a|·|ä|) at the end of the step, times (ε·7!)^{1/7}.
    ///
    /// Where a particle's acceleration passes through zero (the middle body of the
    /// figure-eight at t = 0) that ratio vanishes although the motion is nearly straight and
    /// easy to follow; asking for ever shorter steps there would never end. Each particle's
    /// time is therefore at least |ȧ|/|ä|, which is the same 1/ω on a circular orbit.
    pub(super) fn next_step(&self, dt: f64) -> f64 {
        let mut min_tau2 = f64::INFINITY;
        for (i, b) in self.b.iter().enumerate() {
            let (mut a, mut j, mut s) = (self.a0[i], DVec3::ZERO, DVec3::ZERO);
            for (m, bm) in b.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)] // m < 7
                let k = (m + 1) as f64;
                a += *bm;
                j += *bm * k;
                s += *bm * (k * (k - 1.0));
            }
            let (y2, y3, y4) = (a.length_squared(), j.length_squared(), s.length_squared());
            let denominator = y3 + (y2 * y4).sqrt();
            if denominator > 0.0 && y4 > 0.0 {
                min_tau2 = min_tau2.min((2.0 * y2 / denominator).max(y3 / y4));
            }
        }
        if min_tau2.is_finite() {
            det::pow(self.epsilon * 5040.0, 1.0 / 7.0) * min_tau2.sqrt() * dt
        } else {
            dt / SAFETY
        }
    }

    /// Rescales the fitted polynomials to a step `q` times as long.
    pub(super) fn rescale_fit(&mut self, q: f64) {
        if q > MAX_STRETCH {
            for poly in self.b.iter_mut().chain(&mut self.e) {
                *poly = [DVec3::ZERO; 7];
            }
            return;
        }
        for poly in self.b.iter_mut().chain(&mut self.e) {
            let mut qk = q;
            for coefficient in poly.iter_mut() {
                *coefficient *= qk;
                qk *= q;
            }
        }
    }

    /// Iterates predictor and corrector over the eight substeps of a step `dt` until the fit
    /// of the accelerations stops changing.
    #[allow(clippy::needless_range_loop)] // s and j index several tables at once
    pub(super) fn converge(&mut self, forces: &mut impl Forces, dt: f64) {
        let co = coefficients();
        self.g_from_b();
        let mut error_last = f64::INFINITY;
        for iteration in 0..MAX_ITERATIONS {
            let mut max_change = 0.0f64;
            let mut max_accel = 0.0f64;
            for s in 1..8 {
                self.predict(H[s], dt, forces.needs_velocities());
                forces.accelerations(
                    self.t + H[s] * dt,
                    &self.scratch_x,
                    &self.scratch_v,
                    &mut self.scratch_a,
                );
                self.evaluations += 1;
                let r = &co.r[s];
                for i in 0..self.len() {
                    // Divided differences give the Newton coefficient gₛ.
                    let mut gs = (self.scratch_a[i] - self.a0[i]) * r[0];
                    for j in 1..s {
                        gs = (gs - self.g[i][j - 1]) * r[j];
                    }
                    let change = gs - self.g[i][s - 1];
                    self.g[i][s - 1] = gs;
                    for m in 0..s {
                        self.b[i][m] += change * co.c[s][m + 1];
                    }
                    if s == 7 {
                        max_change = max_change.max(change.abs().max_element());
                        max_accel = max_accel.max(self.scratch_a[i].abs().max_element());
                    }
                }
            }
            let error = if max_accel > 0.0 {
                max_change / max_accel
            } else {
                0.0
            };
            // Converged to rounding, or the corrector stopped improving.
            if error < 1e-16 || (iteration > 1 && error >= error_last) {
                break;
            }
            error_last = error;
        }
    }

    /// Positions (and velocities) at substep `h` of a step `dt` into the scratch arrays.
    pub(super) fn predict(&mut self, h: f64, dt: f64, velocities: bool) {
        let hd = h * dt;
        for i in 0..self.len() {
            let b = &self.b[i];
            let increment = position_increment(b, self.v[i], self.a0[i], h, hd);
            self.scratch_x[i] = self.x[i] + (increment - self.comp_x[i]);
            if velocities {
                let increment = velocity_increment(b, self.a0[i], h, hd);
                self.scratch_v[i] = self.v[i] + (increment - self.comp_v[i]);
            } else {
                self.scratch_v[i] = self.v[i];
            }
        }
    }

    /// Commits the step: new positions and velocities (compensated), the prediction of the
    /// next step's fit, and its size. A step cut short (`clipped`) is likely followed by one
    /// as short (game ticks), so its fit is carried over unstretched.
    pub(super) fn finish(&mut self, dt: f64, dt_new: f64, clipped: bool) {
        for i in 0..self.len() {
            let b = &self.b[i];
            let (mut px, mut pv) = (DVec3::ZERO, DVec3::ZERO);
            for (m, bm) in b.iter().enumerate() {
                px += *bm * X_WEIGHT[m];
                pv += *bm * V_WEIGHT[m];
            }
            let dx = self.v[i] * dt + (self.a0[i] * 0.5 + px) * (dt * dt);
            let dv = (self.a0[i] + pv) * dt;
            kahan(&mut self.x[i], &mut self.comp_x[i], dx);
            kahan(&mut self.v[i], &mut self.comp_v[i], dv);
        }
        self.t += dt;
        self.last.clone_from(&self.b);
        // The next fit starts from this one, expanded about the new start:
        // a(1 + q·h') = a(1) + Σₘ h'^{m+1}·q^{m+1}·Σ_{j≥m} C(j+1, m+1)·bⱼ.
        let fitted = if clipped { dt } else { dt_new };
        let q = fitted / dt;
        for i in 0..self.len() {
            let b = self.b[i];
            let mut predicted = [DVec3::ZERO; 7];
            let mut qk = q;
            for (m, p) in predicted.iter_mut().enumerate() {
                for (j, bj) in b.iter().enumerate().skip(m) {
                    *p += *bj * binomial(j + 1, m + 1);
                }
                *p *= qk;
                qk *= q;
            }
            for m in 0..7 {
                // Keep the last correction to the prediction (Rein & Spiegel 2015, §2.6).
                let correction = b[m] - self.e[i][m];
                self.e[i][m] = predicted[m];
                self.b[i][m] = predicted[m] + correction;
            }
        }
        self.dt = dt_new;
        self.fitted_dt = fitted;
    }

    /// Newton coefficients g from the polynomial coefficients b (the triangular inverse of
    /// bₘ = Σₖ c[k][m+1]·gₖ).
    pub(super) fn g_from_b(&mut self) {
        let co = coefficients();
        for (b, g) in self.b.iter().zip(&mut self.g) {
            for k in (1..8).rev() {
                let mut value = b[k - 1];
                for later in k + 1..8 {
                    value -= g[later - 1] * co.c[later][k];
                }
                g[k - 1] = value;
            }
        }
    }
}
