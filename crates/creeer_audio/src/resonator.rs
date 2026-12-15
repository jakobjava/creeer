//! A bank of resonators, one per mode (audio thread). Each is a complex one-pole, z ← p·z + g·x
//! with p = e^(−d/fs)·e^(i·2πf/fs), its output the imaginary part: an impulse of 1 rings it as
//! g·e^(−d·t)·sin(2πf·t). The complex form keeps low, long-ringing modes accurate in f32, where
//! a real two-pole's coefficient 2r·cos θ loses them (it rounds to 2).

use crate::modes::{MAX_MODES, Mode, Modes};

/// The smallest effective decay a bank ever runs (1/s), m19.
///
/// `Voice::done` needs a mode's reach below 1e-4 of its peak: that takes
/// ln(10⁴)/decay seconds. Bounding a voice's slot hold to 600 s of ringing therefore
/// needs decay ≥ ln(10⁴)/600 ≈ 0.01535/s, applied here where every mode is loaded into
/// a bank (the one path). No shipped mode is shortened: the smallest shipped loss is
/// steel's η = 3e-4, and modes are kept only at ≥20 Hz, so shipped decays are at least
/// π·20·3e-4 ≈ 0.0188/s (every shipped matter measured; see ADR-00XX).
pub(crate) const MIN_DECAY: f32 = 0.015_350_6;

/// Whether the bank at `rate` runs mode `m` (the one inclusion rule, shared by `new`
/// and by `retuned`'s state mapping).
fn audible(m: &Mode, rate: f32) -> bool {
    m.freq.is_finite()
        && m.decay.is_finite()
        && m.amp.is_finite()
        && m.decay >= 0.0
        && m.freq < 0.45 * rate
        && m.amp > 0.0
}

/// The resonators of one sound.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bank {
    re: [f32; MAX_MODES],
    im: [f32; MAX_MODES],
    pole: [(f32, f32); MAX_MODES],
    gain: [f32; MAX_MODES],
    len: usize,
}

impl Bank {
    /// The resonators of `modes` at `rate` samples a second (modes above 0.45 of it left out).
    pub fn new(modes: &Modes, rate: f32) -> Self {
        let mut bank = Self::default();
        if !rate.is_finite() || rate <= 0.0 {
            return bank;
        }
        for m in modes.as_slice() {
            // Non-finite or negative-decay modes never become poles: a NaN decay is a NaN
            // pole forever, a negative one grows without bound. Silence for that mode.
            if !audible(m, rate) {
                continue;
            }
            // The decay floor (m19), with the f32 rounding taken downward: at 48 kHz
            // a decay under ~0.0014/s rounds exp(-decay/rate) to exactly 1.0f32 (an
            // eternal sine), and even at the floor the nearest f32 can sit half an
            // ulp above the true pole, costing ~7% of the decay. Stepping one bit
            // down when the cast rounds up keeps the effective decay ≥ the floor.
            let decay = f64::from(m.decay.max(MIN_DECAY));
            let target = (-decay / f64::from(rate)).exp();
            #[allow(clippy::cast_possible_truncation)] // the step-down below undoes an up-rounding
            let mut r = target as f32;
            if f64::from(r) > target {
                r = f32::from_bits(r.to_bits().saturating_sub(1));
            }
            let r = r.min(1.0 - f32::EPSILON);
            let theta = std::f32::consts::TAU * m.freq / rate;
            let k = bank.len;
            bank.pole[k] = (r * theta.cos(), r * theta.sin());
            bank.gain[k] = m.amp;
            bank.len += 1;
        }
        bank
    }

    /// This bank's modes rebuilt at `new_rate`, each surviving mode keeping its ringing
    /// state (m18: a device rate change rebuilds filters, it does not silence a ring).
    /// Modes are matched by their place in `modes` (at most 24, so the double loop is
    /// trivial and allocates nothing).
    pub fn retuned(&self, modes: &Modes, old_rate: f32, new_rate: f32) -> Self {
        let mut bank = Self::new(modes, new_rate);
        if !(old_rate.is_finite() && old_rate > 0.0) || bank.len == 0 {
            return bank;
        }
        let mut new_index = 0;
        for (index, mode) in modes.as_slice().iter().enumerate() {
            if !audible(mode, new_rate) {
                continue;
            }
            // This mode's slot in a bank built at the old rate.
            let mut old_index = 0;
            let mut found = None;
            for (other_index, other) in modes.as_slice().iter().enumerate() {
                if audible(other, old_rate) {
                    if other_index == index {
                        found = Some(old_index);
                    }
                    old_index += 1;
                }
            }
            if let Some(old) = found.filter(|&o| o < self.len) {
                bank.re[new_index] = self.re[old];
                bank.im[new_index] = self.im[old];
            }
            new_index += 1;
        }
        bank
    }

    /// One sample: the input `x` (an impulse of 1 rings each mode at its amplitude), and the
    /// sum of the modes.
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let mut out = 0.0;
        for k in 0..self.len {
            let (pr, pi) = self.pole[k];
            let (re, im) = (self.re[k], self.im[k]);
            self.re[k] = pr * re - pi * im + self.gain[k] * x;
            let im = pr * im + pi * re;
            self.im[k] = im;
            out += im;
        }
        out
    }

    /// The most its output can be now (the sum of its modes' magnitudes).
    pub fn reach(&self) -> f32 {
        (0..self.len)
            .map(|k| (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt())
            .sum()
    }

    /// How many resonators it runs.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it runs none.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}
