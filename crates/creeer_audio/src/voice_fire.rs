use super::*;

impl Voice {
    /// Fire: its low roar (the flame's own, low), its hiss (the gas it draws) and its crackle
    /// (moisture popping in the fuel). The heat eases the whole, the flow the hiss, the moisture
    /// the pops: pressure as the square root of each (energy in, pressure out).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fire(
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
            && self.rng.unit() < crackle * moisture.clamp(0.0, 2.0) * share.sqrt() * self.dt
        {
            let amp = 0.5 + self.rng.unit();
            let pop = amp
                * whole
                * (1.0 - roar_f - hiss_f).max(0.0)
                * moisture.clamp(0.0, 1.0).sqrt()
                * share.sqrt();
            let x = pop * self.spec.click.contact / self.dt;
            out += self.radiate.run(self.contact.run(x)) * self.spec.click.gain;
        }
        out
    }
}
