//! A voice drive split out of voice.rs for the line limit: grain bursts, the
//! per-sample drive and creak slips.

use super::*;

impl Voice {
    /// The rate of grains now (a second).
    pub(super) fn grain_rate(&self, shape: Envelope, seconds: f32) -> f32 {
        let burst = |t: f32, attack: f32, decay: f32| {
            if t < 0.0 {
                0.0
            } else if t < attack {
                t / attack
            } else {
                (-(t - attack) / decay).exp()
            }
        };
        let envelope = match shape {
            Envelope::Burst if self.t < seconds => burst(self.t, 0.1 * seconds, 0.3 * seconds),
            Envelope::Burst => 0.0,
            Envelope::Step { toe } => {
                burst(self.t, 0.005, 0.025) + 0.5 * burst(self.t - toe, 0.005, 0.025)
            }
        };
        self.grains.rate * envelope
    }

    /// The drive this sample: (into the modes, into the click).
    pub(super) fn drive(&mut self) -> (f32, f32) {
        match self.spec.excite {
            Excite::Blow => (if self.t < 0.5 * self.dt { 1.0 } else { 0.0 }, 1.0),
            Excite::Grains {
                seconds,
                exponent,
                shape,
                ..
            } => {
                if self.rng.unit() >= self.grain_rate(shape, seconds) * self.dt {
                    return (0.0, 0.0);
                }
                let a = self.rng.power_law(exponent, 1000.0).sqrt() * self.grains.per_energy;
                let a = if self.rng.unit() < 0.5 { -a } else { a };
                // A grain's click: a pulse of its contact's length, as an impulse of that area.
                (a, a * self.spec.click.contact / self.dt)
            }
            Excite::Rub { force, .. } => {
                self.level +=
                    self.ease_level * (if self.stopping { 0.0 } else { force } - self.level);
                // This sample's impulse (N·s) at unit RMS; patch shaking via the click.
                let noise = self.noise.run(self.rng.signed()) * self.noisy;
                (noise * self.level * self.dt, noise * self.level)
            }
            Excite::Creak { rate, level } => {
                self.level +=
                    self.ease_level * (if self.stopping { 0.0 } else { level } - self.level);
                (self.slip(rate), 0.0)
            }
            Excite::Wind { .. } => (0.0, 0.0),
        }
    }

    /// A creak's slip this sample, if one comes.
    pub(super) fn slip(&mut self, rate: f32) -> f32 {
        let c = &mut self.creak;
        if c.left <= 0.0 {
            if self.stopping || self.rng.unit() >= rate * self.dt {
                return 0.0;
            }
            // Stick–slip burst: 0.25–0.75 s, slips speeding up 1.5–2.5x.
            c.length = 0.25 + 0.5 * self.rng.unit();
            c.left = c.length;
            c.rate = 12.0 + 15.0 * self.rng.unit();
            c.to = c.rate * (1.5 + self.rng.unit());
            c.phase = 0.0;
        }
        let c = &mut self.creak;
        let through = 1.0 - c.left / c.length;
        c.left -= self.dt;
        c.phase += (c.rate + (c.to - c.rate) * through) * self.dt;
        if c.phase < 1.0 {
            return 0.0;
        }
        c.phase -= 1.0 + 0.2 * (self.rng.unit() - 0.5);
        let swell = (std::f32::consts::PI * through).sin();
        self.level * swell * (0.7 + 0.6 * self.rng.unit())
    }
}
