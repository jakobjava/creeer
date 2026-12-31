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
            Excite::Teeth { rate, jitter, .. } => {
                self.level += self.ease_level
                    * (if self.stopping {
                        0.0
                    } else {
                        self.tooth_asked()
                    } - self.level);
                let share = self.tooth(rate, jitter);
                (share, share * self.spec.click.contact / self.dt)
            }
            Excite::Sever {
                force,
                corner: _corner,
                tear_rate,
                tear_level,
                exponent,
            } => {
                self.level +=
                    self.ease_level * (if self.stopping { 0.0 } else { force } - self.level);
                let share = if force > 0.0 {
                    (self.level / force).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let tear = if self.rng.unit() < tear_rate * self.dt {
                    let most = crate::teeth::TEARS_UP_TO;
                    let a = self.rng.power_law(exponent, most).sqrt() * tear_level * share;
                    if self.rng.unit() < 0.5 { -a } else { a }
                } else {
                    0.0
                };
                // (A tear lasts as long as the edge takes over it, as the roughness it hisses at does.)
                let pushes = self.rng.signed() * self.noisy * self.level + tear / self.dt;
                let pushes = self.noise.run(pushes);
                (pushes * self.dt, pushes)
            }
            Excite::Fire { .. } => (0.0, 0.0),
            Excite::Wind { .. } => (0.0, 0.0),
        }
    }

    /// The drive a [`Teeth`](Excite::Teeth) eases to: its per-tooth impulse (N·s).
    fn tooth_asked(&self) -> f32 {
        match self.spec.excite {
            Excite::Teeth { tooth, .. } => tooth,
            _ => 0.0,
        }
    }

    /// A tooth's impulse this sample, if one comes: `rate` teeth a second pass, each carrying the
    /// eased impulse (N·s), their spacing uneven by `jitter` (a share of the period).
    pub(super) fn tooth(&mut self, rate: f32, jitter: f32) -> f32 {
        if !(rate.is_finite() && rate > 0.0) {
            self.teeth = 1e6;
            return 0.0;
        }
        self.teeth -= self.dt;
        if self.teeth > 0.0 {
            return 0.0;
        }
        let asked = self.tooth_asked();
        let share = if asked > 0.0 {
            (self.level / asked).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let period = 1.0 / rate;
        let uneven = period * (1.0 + jitter * (2.0 * self.rng.unit() - 1.0));
        self.teeth = uneven.clamp(0.2 * period, 3.0 * period).max(self.dt);
        if self.stopping && self.level <= 0.0 {
            self.teeth = 1e6;
        }
        share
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
