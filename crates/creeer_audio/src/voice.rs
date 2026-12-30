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

/// Brings noise LP'd at `corner` Hz to unit RMS (bandwidth 1.11·corner of half rate).
fn unit_noise(corner: f32, rate: f32) -> f32 {
    let rate = sane_rate(rate);
    let corner = if corner.is_finite() {
        corner.max(0.0)
    } else {
        0.0
    };
    let kept = (2.22 * corner.min(0.45 * rate) / rate).min(1.0);
    if kept > 0.0 && kept.is_finite() {
        3f32.sqrt() / kept.sqrt()
    } else {
        1.0
    }
}

/// A per-second ease as a per-sample coefficient: `1 − exp(−per_second/rate)`. The
/// continuous levels used to ease by 0.002 (rub/creak) and 0.0005 (wind) *per sample* —
/// at 48 kHz those are 96/s and 24/s, the values kept here so 48 kHz behaviour is
/// unchanged while 8 kHz fades take the same seconds (m17).
fn ease_coeff(per_second: f32, rate: f32) -> f32 {
    1.0 - (-per_second / sane_rate(rate)).exp()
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

/// The filters a spec wants at `rate`, built fresh (also `set_rate`'s retune path).
struct Built {
    contact: Biquad,
    radiate: Biquad,
    noise: Biquad,
    roar: Biquad,
    noisy: f32,
    roar_noisy: f32,
    gust_k: f32,
    gust_norm: f32,
}

fn build_filters(spec: &VoiceSpec, rate: f32) -> Built {
    let contact = Biquad::lowpass(
        1.0 / (std::f32::consts::PI * spec.click.contact.max(1e-6)),
        0.707,
        rate,
    );
    let mut radiate = if spec.click.baffled {
        Biquad::highpass1(spec.click.corner, rate)
    } else {
        Biquad::highpass(spec.click.corner, 0.707, rate)
    };
    let mut noise = Biquad::lowpass(1000.0, 0.707, rate);
    let mut roar_filt = Biquad::lowpass(1.0, 0.707, rate); // default; a fire sets its own
    let mut noisy = 1.0;
    let mut roar_noisy = 1.0;
    let mut gust_k = 0.0;
    let mut gust_norm = 0.0;
    match spec.excite {
        Excite::Rub { corner, .. } => {
            noise = Biquad::lowpass(corner, 0.707, rate);
            noisy = unit_noise(corner, rate);
        }
        Excite::Wind { speed, .. } => {
            let corner = 200.0 + 40.0 * speed;
            noise = Biquad::lowpass(corner, 0.707, rate);
            noisy = unit_noise(corner, rate);
            radiate = Biquad::highpass(40.0, 0.707, rate);
            // A true 0.08 Hz gust corner (the audio corner floor of 1 Hz would make it
            // flutter, not gust), normalised to unit variance (m14).
            gust_k = 1.0 - (-2.0 * std::f32::consts::PI * 0.08 / rate).exp();
            gust_norm = if gust_k > 0.0 && gust_k.is_finite() {
                (3.0 * (2.0 - gust_k) / gust_k).sqrt()
            } else {
                0.0
            };
        }
        Excite::Sever { corner, .. } => {
            noise = Biquad::lowpass(corner, 0.707, rate);
            noisy = unit_noise(corner, rate);
        }
        Excite::Fire { hiss, roar, .. } => {
            noise = Biquad::lowpass(hiss, 0.707, rate);
            noisy = unit_noise(hiss, rate);
            roar_filt = Biquad::lowpass(roar, 0.707, rate);
            roar_noisy = unit_noise(roar, rate);
        }
        _ => {}
    }
    Built {
        contact,
        radiate,
        noise,
        roar: roar_filt,
        noisy,
        roar_noisy,
        gust_k,
        gust_norm,
    }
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
        let built = build_filters(&spec, rate);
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
            ease_level: ease_coeff(96.0, rate),
            ease_wind: ease_coeff(24.0, rate),
            t: 0.0,
            wait,
            grains: Grains::default(),
            creak: Creaking::default(),
            teeth: 0.01,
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
        let built = build_filters(&self.spec, rate);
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
        self.ease_level = ease_coeff(96.0, rate);
        self.ease_wind = ease_coeff(24.0, rate);
    }

    /// A continuous sound's drive changed (its kind kept), or its place. The peak and
    /// the noise RMS normalisation follow the new drive through the same retune path
    /// a fresh `Play` takes (m11, m13).
    pub fn change(&mut self, excite: Excite, at: DVec3, rate: f32) {
        if std::mem::discriminant(&excite) == std::mem::discriminant(&self.spec.excite) {
            match excite {
                Excite::Rub { corner, .. } => {
                    self.noise.retune(&Biquad::lowpass(corner, 0.707, rate));
                    self.noisy = unit_noise(corner, rate);
                }
                Excite::Wind { speed, .. } => {
                    let corner = 200.0 + 40.0 * speed;
                    self.noise.retune(&Biquad::lowpass(corner, 0.707, rate));
                    self.noisy = unit_noise(corner, rate);
                }
                Excite::Sever { corner, .. } => {
                    self.noise.retune(&Biquad::lowpass(corner, 0.707, rate));
                    self.noisy = unit_noise(corner, rate);
                }
                Excite::Fire { hiss, roar, .. } => {
                    self.noise.retune(&Biquad::lowpass(hiss, 0.707, rate));
                    self.noisy = unit_noise(hiss, rate);
                    self.roar.retune(&Biquad::lowpass(roar, 0.707, rate));
                    self.roar_noisy = unit_noise(roar, rate);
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

    /// Fire: its low roar (the flame's own, low), its hiss (the gas it draws) and its crackle
    /// (moisture popping in the fuel). The heat eases the whole, the flow the hiss, the moisture
    /// the pops: pressure as the square root of each (energy in, pressure out).
    #[allow(clippy::too_many_arguments)]
    fn fire(
        &mut self,
        heat: f32,
        flow: f32,
        moisture: f32,
        _hiss: f32,
        _roar: f32,
        roar_f: f32,
        hiss_f: f32,
        crackle: f32,
    ) -> f32 {
        let target = if self.stopping { 0.0 } else { heat };
        self.level += self.ease_level * (target - self.level);
        let share = if heat > 0.0 {
            (self.level / heat).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let whole = self.spec.peak.max(0.0);
        let roar_u = self.roar.run(self.rng.signed()) * self.roar_noisy;
        let hiss_u = self.noise.run(self.rng.signed()) * self.noisy;
        let mut out = roar_u * whole * roar_f * share.sqrt()
            + hiss_u * whole * hiss_f * flow.clamp(0.0, 16.0).sqrt() * share.sqrt();
        // A pop: a pulse of its contact's length, as an impulse of that area (as a grain's click).
        if !self.stopping
            && self.rng.unit()
                < crackle * moisture.clamp(0.0, 2.0) * share.sqrt() * self.dt
        {
            let amp = 0.5 + self.rng.unit();
            let pop = amp * whole * (1.0 - roar_f - hiss_f).max(0.0)
                * moisture.clamp(0.0, 1.0).sqrt()
                * share.sqrt();
            let x = pop * self.spec.click.contact / self.dt;
            out += self.radiate.run(self.contact.run(x)) * self.spec.click.gain;
        }
        out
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

#[cfg(test)]
#[path = "voice_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "voice_minors_tests.rs"]
mod minors_tests;
