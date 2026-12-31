//! One sound as it plays (audio thread): its modes' resonators, the click of the contact, and
//! what sets them going: one blow, a burst of grains (footsteps on loose ground, a crack), or a
//! continuous drive (rubbing, creaking, wind). Its output is the pressure it makes a metre away
//! (Pa); where it is heard from is the mixer's (`space.rs`). What a sound is made of is
//! [`VoiceSpec`] (`spec.rs`, re-exported here).

use crate::filters::{Biquad, OnePole, sane_rate};
use crate::resonator::Bank;
use crate::rng::Rng;
use creeer_math::glam::DVec3;

pub(crate) use crate::spec::audible_peak;
pub use crate::spec::{Bus, Click, Envelope, Excite, VoiceSpec};

/// A grain burst's state.
#[derive(Clone, Copy, Debug, Default)]
struct Grains {
    /// Grains a second per unit of the envelope; each one's amplitude per √energy.
    rate: f32,
    per_energy: f32,
}

/// A creak's burst state (time left, length, slip rate now/to, phase).
#[derive(Clone, Copy, Debug, Default)]
struct Creaking {
    left: f32,
    length: f32,
    rate: f32,
    to: f32,
    phase: f32,
}

/// A sound playing.
#[derive(Clone, Debug)]
pub struct Voice {
    pub spec: VoiceSpec,
    bank: Bank,
    contact: Biquad,
    radiate: Biquad,
    noise: Biquad,
    roar: Biquad,
    /// What brings the low-passed noise to an RMS of 1.
    noisy: f32,
    roar_noisy: f32,
    gust: (f32, OnePole),
    /// Brings the gust one-pole's output to unit variance (m14): white input of
    /// variance 1/3 through a one-pole of coefficient k lands at k/(3(2−k)), so this
    /// is √(3(2−k)/k) — σ ≈ 1 by construction at any rate.
    gust_norm: f32,
    rng: Rng,
    /// Samples a second it was built/retuned at, and seconds a sample (0: silent).
    rate: f32,
    dt: f32,
    /// Per-sample ease coefficients for the continuous levels (m17): per-second
    /// rates turned into per-sample steps at this voice's rate.
    ease_level: f32,
    ease_wind: f32,
    /// Its time since it began (s), and samples still to wait (its sound's travel).
    pub t: f32,
    pub wait: u32,
    grains: Grains,
    creak: Creaking,
    /// Seconds to the next tooth of a [`Teeth`](Excite::Teeth) drive.
    teeth: f32,
    /// A continuous sound's drive as heard now (eased to the asked), and whether it was stopped.
    level: f32,
    pub stopping: bool,
}

/// The mean of a power law of `exponent` capped at 1000 (`Rng::power_law`).
#[allow(clippy::float_cmp)] // the singularity at exactly 2 is the branch's whole point
fn mean_energy(exponent: f32) -> f32 {
    let (t, m) = (exponent, 1000.0f32);
    // At t = 2 it divides by zero; the limit is 1 + ln(m).
    if t == 2.0 {
        return 1.0 + m.ln();
    }
    (t - 1.0) * (m.powf(2.0 - t) - 1.0) / (2.0 - t) + m * m.powf(1.0 - t)
}

impl Voice {
    /// `spec` begun at `rate` samples a second, after `wait` samples. A degenerate
    /// rate makes a silent voice (filters at a sane rate, no samples ever sounded).
    pub fn new(mut spec: VoiceSpec, rate: f32, wait: u32) -> Self {
        // A non-finite grain exponent would poison every grain it drove; use a crackling 1.5.
        if let Excite::Grains { exponent, .. } = &mut spec.excite
            && !exponent.is_finite()
        {
            *exponent = 1.5;
        }
        let silent = !(rate.is_finite() && rate > 0.0);
        let rate = sane_rate(rate);
        // The peak counts only modes a bank at this rate runs (m21).
        spec.peak = audible_peak(&spec, rate);
        let built = build::build_filters(&spec, rate);
        let mut gust_filter = OnePole::default();
        gust_filter.set(built.gust_k);
        let mut voice = Self {
            spec,
            bank: Bank::new(&spec.modes, rate),
            contact: built.contact,
            radiate: built.radiate,
            noise: built.noise,
            roar: built.roar,
            noisy: built.noisy,
            roar_noisy: built.roar_noisy,
            gust: (0.0, gust_filter),
            gust_norm: built.gust_norm,
            rng: Rng::new(spec.seed),
            rate,
            dt: if silent { 0.0 } else { 1.0 / rate },
            ease_level: build::ease_coeff(96.0, rate),
            ease_wind: build::ease_coeff(24.0, rate),
            t: 0.0,
            wait,
            grains: Grains::default(),
            creak: Creaking::default(),
            teeth: match spec.excite {
                Excite::Teeth { first_tooth, .. } => first_tooth.max(0.0),
                _ => 0.0,
            },
            level: 0.0,
            stopping: false,
        };
        if let Excite::Grains {
            count,
            seconds,
            exponent,
            shape,
        } = spec.excite
        {
            let area = match shape {
                Envelope::Burst => 0.335 * seconds,
                Envelope::Step { .. } => 1.5 * (0.0025 + 0.025),
            };
            voice.grains = Grains {
                rate: count / area,
                per_energy: 1.0 / (count.max(1.0) * mean_energy(exponent)).sqrt(),
            };
            // A degenerate burst (non-finite count/seconds) is silent, never NaN grains.
            if !voice.grains.rate.is_finite() || !voice.grains.per_energy.is_finite() {
                voice.grains = Grains::default();
            }
        }
        voice
    }

    /// Rebuilt at a new device rate (m18): filters retuned, each bank mode keeping its
    /// ringing state, the travel wait rescaled from samples to seconds and back. The
    /// spec, elapsed time, eased level, grain/creak state and RNG all carry over.
    #[allow(clippy::float_cmp)] // rate identity is exact: the same f32 the mixer carries
    pub fn set_rate(&mut self, rate: f32) {
        if !(rate.is_finite() && rate > 0.0) || rate == self.rate {
            return;
        }
        let old = self.rate;
        let built = build::build_filters(&self.spec, rate);
        self.contact.retune(&built.contact);
        self.radiate.retune(&built.radiate);
        self.noise.retune(&built.noise);
        self.roar.retune(&built.roar);
        self.noisy = built.noisy;
        self.roar_noisy = built.roar_noisy;
        self.bank = self.bank.retuned(&self.spec.modes, old, rate);
        self.gust.1.set(built.gust_k);
        self.gust_norm = built.gust_norm;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a rescaled wait
        {
            self.wait = (f64::from(self.wait) / f64::from(old) * f64::from(rate)).round() as u32;
        }
        self.rate = rate;
        self.dt = 1.0 / rate;
        self.ease_level = build::ease_coeff(96.0, rate);
        self.ease_wind = build::ease_coeff(24.0, rate);
    }

    /// A continuous sound's drive changed (its kind kept), or its place. The peak and
    /// the noise RMS normalisation follow the new drive through the same retune path
    /// a fresh `Play` takes (m11, m13).
    pub fn change(&mut self, excite: Excite, at: DVec3, rate: f32) {
        if std::mem::discriminant(&excite) == std::mem::discriminant(&self.spec.excite) {
            match excite {
                Excite::Rub { corner, .. } => {
                    self.noise.retune(&Biquad::lowpass(corner, 0.707, rate));
                    self.noisy = build::unit_noise(corner, rate);
                }
                Excite::Wind { speed, .. } => {
                    let corner = 200.0 + 40.0 * speed;
                    self.noise.retune(&Biquad::lowpass(corner, 0.707, rate));
                    self.noisy = build::unit_noise(corner, rate);
                }
                Excite::Sever { corner, .. } => {
                    self.noise.retune(&Biquad::lowpass(corner, 0.707, rate));
                    self.noisy = build::unit_noise(corner, rate);
                }
                Excite::Fire { hiss, roar, .. } => {
                    self.noise.retune(&Biquad::lowpass(hiss, 0.707, rate));
                    self.noisy = build::unit_noise(hiss, rate);
                    self.roar.retune(&Biquad::lowpass(roar, 0.707, rate));
                    self.roar_noisy = build::unit_noise(roar, rate);
                }
                _ => {}
            }
            self.spec = self.spec.retuned(excite, at);
        }
    }

    /// The next sample of its pressure a metre away (Pa).
    pub fn sample(&mut self) -> f32 {
        if self.dt == 0.0 {
            return 0.0;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return 0.0;
        }
        let out = if let Excite::Wind { level, .. } = self.spec.excite {
            self.wind(level)
        } else if let Excite::Fire {
            heat,
            flow,
            moisture,
            hiss,
            roar,
            roar_f,
            hiss_f,
            crackle,
        } = self.spec.excite
        {
            self.fire(heat, flow, moisture, hiss, roar, roar_f, hiss_f, crackle)
        } else {
            let (modes, click) = self.drive();
            let clicked = self.radiate.run(self.contact.run(click)) * self.spec.click.gain;
            self.bank.tick(modes) + clicked
        };
        self.t += self.dt;
        out
    }

    /// Wind: slow-gusting noise, pressure as speed cubed (Curle 1955).
    fn wind(&mut self, level: f32) -> f32 {
        let target = if self.stopping { 0.0 } else { level };
        self.level += self.ease_wind * (target - self.level);
        let g = &mut self.gust;
        g.0 = g.1.run(self.rng.signed());
        let gusting = (1.0 + 0.3 * (g.0 * self.gust_norm).clamp(-2.5, 2.5)).max(0.1);
        let noise = self.radiate.run(self.noise.run(self.rng.signed())) * self.noisy;
        noise * self.level * gusting * gusting * gusting
    }

    /// Eased continuous level in Pa/m: `peak` × level/asked; degenerate reads 0.
    fn level_pa(&self) -> f32 {
        let asked = match self.spec.excite {
            Excite::Rub { force: asked, .. }
            | Excite::Creak { level: asked, .. }
            | Excite::Wind { level: asked, .. }
            | Excite::Teeth { tooth: asked, .. }
            | Excite::Sever { force: asked, .. }
            | Excite::Fire { heat: asked, .. } => asked,
            _ => 0.0,
        };
        let pa = if asked <= 0.0 {
            0.0
        } else {
            self.spec.peak * (self.level / asked)
        };
        if pa.is_finite() { pa } else { 0.0 }
    }

    /// The loudest it can still be at a metre (Pa).
    pub fn loudness(&self) -> f32 {
        let drive = match self.spec.excite {
            Excite::Grains { seconds, .. } if self.t < seconds => self.spec.peak,
            e if e.continuous() && self.stopping => self.level_pa(),
            e if e.continuous() => self.level_pa().max(self.spec.peak),
            _ => 0.0,
        };
        let total = self.bank.reach() + drive + if self.t < 0.05 { self.spec.peak } else { 0.0 };
        if total.is_finite() {
            total.max(0.0)
        } else {
            0.0
        }
    }

    /// Whether it has died away (a continuous one only once stopped).
    pub fn done(&self) -> bool {
        if self.wait > 0 {
            return false;
        }
        let quiet = self.bank.reach() < 1e-4 * self.spec.peak.max(1e-6) + 1e-7;
        match self.spec.excite {
            Excite::Blow => self.t > 0.05 && quiet,
            Excite::Grains { seconds, shape, .. } => {
                let end = match shape {
                    Envelope::Burst => seconds,
                    Envelope::Step { toe } => toe + 0.2,
                };
                self.t > end && quiet
            }
            _ => self.stopping && self.level_pa() < 1e-3 * self.spec.peak.max(1e-6) && quiet,
        }
    }
}

#[path = "voice_drive.rs"]
mod drive;

#[path = "voice_fire.rs"]
mod fire_impl;

#[path = "voice_build.rs"]
mod build;

#[cfg(test)]
#[path = "voice_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "voice_minors_tests.rs"]
mod minors_tests;
