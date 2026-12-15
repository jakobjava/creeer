//! The last stage of the mix: a peak limiter that looks 64 samples ahead (the gain falls before a
//! peak arrives, not on it, so it does not crackle), and a soft clip after it, so the output never
//! reaches full scale whatever is played.

/// Samples the limiter looks ahead (1.3 ms at 48 kHz).
const AHEAD: usize = 64;
/// Where the soft clip begins (of full scale).
const KNEE: f32 = 0.9;
/// Fraction of the gain gap the attack may leave unclosed after [`AHEAD`] samples
/// (m16): `(1 - attack)^AHEAD = GAP_RESIDUAL`, so the attack is derived, not guessed:
/// `attack = 1 - GAP_RESIDUAL^(1/AHEAD)`. At 1e-5 the residual gain error on a 100 FS
/// peak is ~1e-5·(1 − 0.009) ≈ 1e-5, landing the peak at ~0.901 FS (soft-clipped
/// ~0.901) instead of the old e^-6 ≈ 0.00248 residue's ~0.999.
const GAP_RESIDUAL: f32 = 1e-5;

/// The limiter.
#[derive(Clone, Debug)]
pub struct Limiter {
    delay: [[f32; 2]; AHEAD],
    at: usize,
    /// The gain wanted (falls at once, recovers slowly) and the gain applied (follows within the
    /// look-ahead).
    want: f32,
    gain: f32,
    /// Hot (above-knee) samples currently in the delay: while any are in flight the
    /// wanted gain does not recover (m16) — recovering inside the look-ahead would
    /// lift the gain before the peak it must tame arrives.
    hot: usize,
    recover: f32,
    attack: f32,
    /// The lowest gain it has applied since asked (1: never limited).
    pub least: f32,
}

impl Limiter {
    /// A limiter for `rate` samples a second: recovering over a fifth of a second.
    pub fn new(rate: f32) -> Self {
        let rate = if rate.is_finite() && rate > 0.0 {
            rate
        } else {
            48_000.0
        };
        Self {
            delay: [[0.0; 2]; AHEAD],
            at: 0,
            want: 1.0,
            gain: 1.0,
            hot: 0,
            recover: 1.0 - (-1.0 / (0.2 * rate)).exp(),
            #[allow(clippy::cast_precision_loss)] // 64
            attack: 1.0 - GAP_RESIDUAL.powf(1.0 / AHEAD as f32),
            least: 1.0,
        }
    }

    /// This limiter's delay and gain state carried to a new device rate (m18): only the
    /// rate-derived recovery changes; samples in flight stay in flight.
    pub fn retuned(&self, rate: f32) -> Self {
        let mut limiter = Self::new(rate);
        limiter.delay = self.delay;
        limiter.at = self.at;
        limiter.want = self.want;
        limiter.gain = self.gain;
        limiter.hot = self.hot;
        limiter.least = self.least;
        limiter
    }

    /// One stereo sample in, the one `AHEAD` samples before it out, limited.
    #[inline]
    pub fn run(&mut self, x: [f32; 2]) -> [f32; 2] {
        // Non-finite samples are silence and never enter the delay/state: garbage in
        // must not become a permanent full-scale DC out.
        let x = x.map(|s| if s.is_finite() { s } else { 0.0 });
        let peak = x[0].abs().max(x[1].abs());
        let target = if peak > KNEE { KNEE / peak } else { 1.0 };
        let out = self.delay[self.at];
        if out[0].abs().max(out[1].abs()) > KNEE {
            self.hot = self.hot.saturating_sub(1);
        }
        // Recovery is held while hot samples are in flight (m16): inside the look-ahead
        // `want` would otherwise climb ~0.0064 toward 1 in 64 samples — twice a 100 FS
        // peak's 0.009 target gain — and the peak would arrive at a lifted gain.
        self.want = if self.hot == 0 {
            (self.want + (1.0 - self.want) * self.recover).min(target)
        } else {
            self.want.min(target)
        };
        // The gain falls toward `want` with the look-ahead attack and climbs back with
        // the release, never snapping up to a rising `want`.
        self.gain += (self.want - self.gain)
            * if self.want < self.gain {
                self.attack
            } else {
                self.recover
            };
        self.least = self.least.min(self.gain);
        self.delay[self.at] = x;
        if peak > KNEE {
            self.hot += 1;
        }
        self.at = (self.at + 1) % AHEAD;
        out.map(|s| soft_clip(s * self.gain))
    }
}

/// Unchanged below the knee, bent smoothly towards full scale above it, never reaching it.
/// A non-finite sample clips to silence (0), never to the cap: `f32::min` ignores NaN, so
/// without this guard NaN emerged as ±0.99999 DC forever.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        let bent = KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh();
        bent.min(0.999_99).copysign(x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M6 companion: `f32::min` ignores NaN, so a NaN sample used to emerge from the clip
    /// as a permanent ±0.99999 DC. Non-finite samples clip to silence.
    #[test]
    fn non_finite_samples_clip_to_silence() {
        assert_eq!(soft_clip(f32::NAN), 0.0);
        assert_eq!(soft_clip(f32::INFINITY), 0.0);
        assert_eq!(soft_clip(f32::NEG_INFINITY), 0.0);
    }

    /// m16: the look-ahead attack closed only 99.75% of the gain gap, so a 100 FS peak
    /// reached ≈0.9985 instead of holding the 0.9 knee.
    #[test]
    fn limiter_holds_knee_on_huge_peak() {
        let mut l = Limiter::new(48_000.0);
        let mut most = 0.0f32;
        for k in 0..48_000 {
            let x = if k == 24_000 { 100.0 } else { 0.0 };
            let y = l.run([x, 0.0]);
            most = most.max(y[0].abs()).max(y[1].abs());
        }
        eprintln!("100 FS impulse through the limiter: peak {most:.4}");
        assert!(most <= 0.95, "peak {most} overshoots the knee");
    }

    #[test]
    fn nothing_comes_out_at_full_scale_whatever_goes_in() {
        let mut l = Limiter::new(48_000.0);
        let mut most = 0.0f32;
        for k in 0..48_000 {
            #[allow(clippy::cast_precision_loss)]
            let t = k as f32 / 48_000.0;
            let x = 40.0 * (t * 700.0).sin();
            let y = l.run([x, -x]);
            most = most.max(y[0].abs()).max(y[1].abs());
        }
        assert!(most < 1.0, "{most}");
        assert!(l.least < 0.05);
        // Quiet sound passes untouched (once through the look-ahead).
        let mut l = Limiter::new(48_000.0);
        let mut out = Vec::new();
        for k in 0..200 {
            #[allow(clippy::cast_precision_loss)]
            out.push(l.run([0.1 * (k as f32 * 0.1).sin(), 0.0])[0]);
        }
        #[allow(clippy::cast_precision_loss)]
        let first = 0.1 * ((150 - AHEAD) as f32 * 0.1).sin();
        assert!((out[150] - first).abs() < 1e-6);
    }
}
