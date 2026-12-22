//! The fuel step: external heat and drying, pyrolysis, char oxidation
//! (research 5.2 rates 1-3 and 5), as an inherent impl split out for the
//! 400-line file limit. Fields are the parent module's, visible here as a
//! submodule.

use super::{
    BOIL_K, CARBON_OXIDATION_J_PER_MOL, FuelEnvironment, FuelLump, LATENT_WATER, PYROLYSIS_A,
    PYROLYSIS_EA, StepOutput, WATER_CP, carbon_molar_kg,
};
use creeer_chem::shrinking::Particle;
use creeer_materials::elements::atomic_weight;
use creeer_materials::reaction::{Elements, Reaction, Volatiles};
use creeer_materials::species::R;
use creeer_math::det;

/// Differential form of the shrinking-core series: `dX/dt` at conversion
/// `x` and driving concentration `c`, by differentiating
/// [`Particle::time_to`]'s three closed-form times (film linear in X,
/// layer `1-3(1-X)^(2/3)+2(1-X)`, reaction `1-(1-X)^(1/3)`). Same model,
/// no bisection: calling `Particle::convert` per step costs its fixed
/// 60-iteration inversion, where this is a handful of operations.
fn shrinking_rate(p: &Particle, x: f64, c: f64) -> f64 {
    if c <= 0.0 || x >= 1.0 || p.surface <= 0.0 || p.film == 0.0 {
        return 0.0;
    }
    let left = 1.0 - x;
    let base = p.density * p.radius / (p.b * c);
    let tau_film = if p.film.is_infinite() {
        0.0
    } else {
        base / (3.0 * p.film)
    };
    let tau_layer = base * p.radius / (6.0 * p.diffusivity);
    let tau_reaction = base / p.surface;
    let inv_cbrt = det::pow(left, -1.0 / 3.0);
    let dtdx =
        tau_film + tau_layer * 2.0 * (inv_cbrt - 1.0) + tau_reaction * (inv_cbrt * inv_cbrt / 3.0);
    if dtdx.is_finite() && dtdx > 0.0 {
        1.0 / dtdx
    } else {
        0.0
    }
}

/// Solver saturation guard bounds (K) for the retarget readback: a
/// lump's temperature saturates at these bounds instead of
/// extrapolating a vanishing-mass specific enthalpy without bound
/// (burnout spike). These are NOT row-curve validity limits — the
/// enthalpy curve extrapolates linearly past its breakpoints
/// (`Enthalpy::state`) — they are a stated numerical guard on the
/// temperature readback only; the `heat_j` book itself is never
/// clamped (pinned by the test below; ADR-0056 S4 addendum).
pub(crate) const RETARGET_T_MIN_K: f64 = 50.0;
pub(crate) const RETARGET_T_MAX_K: f64 = 4000.0;

impl FuelLump {
    fn retarget(&mut self) {
        let mass = self.mass_kg();
        if mass > 0.0 {
            let specific = self.heat_j / mass;
            self.temp_k = if specific <= self.h_lo_j_kg {
                RETARGET_T_MIN_K
            } else if specific >= self.h_hi_j_kg {
                RETARGET_T_MAX_K
            } else {
                self.enthalpy
                    .temperature(specific, self.temp_k)
                    .clamp(RETARGET_T_MIN_K, RETARGET_T_MAX_K)
            };
        }
    }

    /// Steps the lump `dt` seconds against `env` under `reaction`.
    /// Order (operator split, stated): external heat and drying first
    /// (drying is paid from the step's external heat, so a wet lump's
    /// temperature holds while water leaves), then pyrolysis at the
    /// resulting temperature, then char oxidation. Each sub-step books its
    /// departing sensible enthalpy at the specific enthalpy the mass had
    /// when it left, which is what makes the step ledger in
    /// [`StepOutput`] exact. No allocation: the enthalpy curve is stored,
    /// the row is passed in.
    pub fn step(&mut self, reaction: &Reaction, env: &FuelEnvironment, dt: f64) -> StepOutput {
        assert!(dt > 0.0 && dt.is_finite(), "a fuel step needs a duration");
        assert!(
            env.conductance_w_per_k >= 0.0 && env.oxygen_conc_mol_m3 >= 0.0 && env.film_m_s >= 0.0,
            "environment links cannot be negative"
        );
        let mut out = StepOutput::default();
        let t0 = self.temp_k;

        // 1. External heat, then drying paid from it (research 5.2.1).
        let q_ext = (env.conductance_w_per_k * (env.bath_k - t0) + env.imposed_heat_w) * dt;
        out.external_heat_j = q_ext;
        self.heat_j += q_ext;
        self.retarget();
        if self.water_kg > 0.0 && q_ext > 0.0 {
            let l_eff = LATENT_WATER + WATER_CP * (BOIL_K - t0).max(0.0);
            let dm = self.water_kg.min(q_ext / l_eff);
            let h_now = self.enthalpy.at(self.temp_k);
            out.water_kg = dm;
            out.latent_heat_j = dm * l_eff;
            out.departing_sensible_j += dm * h_now;
            self.heat_j -= out.latent_heat_j + dm * h_now;
            self.water_kg -= dm;
            self.retarget();
        }

        // 2. Pyrolysis (research 5.2.2): Arrhenius on virgin dry mass,
        // gated at the row onset, yield at the peak temperature reached.
        // Char tracks converted*y(peak) telescopically: a rising peak
        // reclassifies already-made char to volatiles (secondary loss,
        // booked as carbon elements, no second reaction heat).
        let t1 = self.temp_k;
        let peak_before = self.peak_k;
        self.peak_k = peak_before.max(t1);
        // Dry mass this step would pyrolyse (0 when no virgin fuel stands
        // over the onset, or the rate underflows the step). Computed here
        // so an external peak rise is charged below whether or not the
        // pyrolysis branch runs: recording the rise without charging it
        // was the step-4 minor-2 leak (a bath ramp after conversion
        // completed raised `peak_k` silently and kept char the higher
        // peak's yield already forbids).
        let delta_would = if self.virgin_kg > 0.0 && t1 > reaction.pyrolysis_onset {
            let k = PYROLYSIS_A * det::exp(-PYROLYSIS_EA / (R * t1));
            self.virgin_kg * (1.0 - det::exp(-k * dt))
        } else {
            0.0
        };
        if t1 > peak_before && delta_would <= 0.0 && self.converted_kg > 0.0 && self.char_kg > 0.0 {
            let loss = (self.converted_kg
                * (reaction.yield_at(peak_before) - reaction.yield_at(t1)))
            .min(self.char_kg);
            if loss > 0.0 {
                let h1 = self.enthalpy.at(t1);
                out.volatile_elements.carbon += loss;
                out.departing_sensible_j += loss * h1;
                out.char_delta_kg -= loss;
                self.heat_j -= loss * h1;
                self.char_kg -= loss;
                self.char_ref_kg = (self.char_ref_kg - loss).max(self.char_kg);
                self.pyro_produced_kg = (self.pyro_produced_kg - loss).max(0.0);
                self.retarget();
            }
        }
        if self.virgin_kg > 0.0 && t1 > reaction.pyrolysis_onset {
            let delta = delta_would;
            if delta > 0.0 {
                let y_new = reaction.yield_at(self.peak_k);
                let y_old = reaction.yield_at(peak_before);
                let produced_raw = delta * y_new - self.converted_kg * (y_old - y_new);
                let applied = produced_raw.max(-self.char_kg);
                let ash_new = delta * reaction.elements.ash;
                let vol_mass = delta - applied - ash_new;
                let e = reaction.elements;
                out.dry_pyrolysed_kg = delta;
                out.volatile_elements = Elements {
                    carbon: delta * e.carbon - applied,
                    hydrogen: delta * e.hydrogen,
                    oxygen: delta * e.oxygen,
                    nitrogen: delta * e.nitrogen,
                    ash: 0.0,
                };
                let primary = (delta * (1.0 - y_new - e.ash))
                    .max(0.0)
                    .min(vol_mass.max(0.0));
                let v = reaction.volatiles;
                out.volatile_species = Volatiles {
                    co: primary * v.co,
                    co2: primary * v.co2,
                    h2o: primary * v.h2o,
                    h2: primary * v.h2,
                    ch4: primary * v.ch4,
                    n2: primary * v.n2,
                };
                out.pyrolysis_heat_j = -reaction.heat_of_pyrolysis * delta;
                out.char_delta_kg += applied;
                out.ash_delta_kg = ash_new;
                let h1 = self.enthalpy.at(t1);
                out.departing_sensible_j += vol_mass * h1;
                self.heat_j += out.pyrolysis_heat_j - vol_mass * h1;
                self.virgin_kg -= delta;
                self.converted_kg += delta;
                self.ash_kg += ash_new;
                self.char_kg += applied;
                self.char_ref_kg = (self.char_ref_kg + applied).max(self.char_kg);
                self.pyro_produced_kg = (self.pyro_produced_kg + applied).max(0.0);
                self.retarget();
            }
        }

        // 3. Char oxidation (research 5.2.3/5): shrinking-core rate at the
        // surface oxygen concentration, carbon leaving as CO2. The oxygen
        // is the stream's (explicit input, not depleted here; step 3's gas
        // lump depletes it), so the solid loses only the carbon's mass.
        let t2 = self.temp_k;
        if self.char_kg > 0.0 && env.oxygen_conc_mol_m3 > 0.0 {
            let particle = self.oxidation_particle(reaction, t2, env.film_m_s);
            let x = self.char_conversion();
            let dx = (shrinking_rate(&particle, x, env.oxygen_conc_mol_m3) * dt).min(1.0 - x);
            let dc = dx * self.char_ref_kg;
            if dc > 0.0 {
                let moles = dc / carbon_molar_kg();
                let oxygen_molar = atomic_weight(8) * 1e-3;
                let q_ox = moles * CARBON_OXIDATION_J_PER_MOL;
                let h2 = self.enthalpy.at(t2);
                out.carbon_oxidised_kg = dc;
                out.co2_kg = moles * (carbon_molar_kg() + 2.0 * oxygen_molar);
                out.oxygen_consumed_kg = moles * 2.0 * oxygen_molar;
                out.oxidation_heat_j = q_ox;
                out.char_delta_kg -= dc;
                out.departing_sensible_j += dc * h2;
                let pyro_present = (self.pyro_produced_kg - self.pyro_oxidised_kg).max(0.0);
                let share = (pyro_present / self.char_kg).clamp(0.0, 1.0);
                self.pyro_oxidised_kg += dc * share;
                self.heat_j += q_ox - dc * h2;
                self.char_kg -= dc;
                self.retarget();
            }
        }
        // 4. Secondary loss on reaction-heat peak rises (step-3 review
        // fix): external (bath/imposed) rises are charged at sub-step 2
        // entry — inside the pyrolysis branch when it runs, and directly
        // when it does not (no virgin fuel, or a rate that underflows the
        // step; step-4 minor 2). Heat released by pyrolysis/oxidation in
        // this step raises temp_k after that charge, so charge it here,
        // telescopically — converted*(y(peak)-y(now)) of char reclassifies
        // to volatile carbon elements, departing at the peak enthalpy, no
        // second reaction heat. The peak is recorded before the departure
        // retarget (the mass leaves at the peak). Guarantee, stated
        // precisely: pyrolysis-born char present tracks
        // converted*y(peak) less what oxidation took, clamped at the
        // char present — a loss beyond the pyrolysis-born remainder
        // draws on born char (`pyro_produced_kg` floors at 0).
        if self.temp_k > self.peak_k && self.converted_kg > 0.0 && self.char_kg > 0.0 {
            let y_old = reaction.yield_at(self.peak_k);
            let y_new = reaction.yield_at(self.temp_k);
            let loss = (self.converted_kg * (y_old - y_new)).min(self.char_kg);
            if loss > 0.0 {
                let peak_now = self.temp_k;
                let h_now = self.enthalpy.at(peak_now);
                out.volatile_elements.carbon += loss;
                out.departing_sensible_j += loss * h_now;
                out.char_delta_kg -= loss;
                self.heat_j -= loss * h_now;
                self.char_kg -= loss;
                self.char_ref_kg = (self.char_ref_kg - loss).max(self.char_kg);
                self.pyro_produced_kg = (self.pyro_produced_kg - loss).max(0.0);
                self.peak_k = peak_now;
                self.retarget();
            }
        }
        self.peak_k = self.peak_k.max(self.temp_k);
        out.temperature_k = self.temp_k;
        out.peak_k = self.peak_k;
        out
    }

    /// Adds `joules` of sensible heat (either sign) from outside the lump's
    /// reaction book — a neighbouring lump or site settling heat with this
    /// one (the hot-site bed's back-radiation refund, ADR-0056 addendum).
    /// The temperature retargets on the row curve so the lump's held
    /// sensible enthalpy changes by exactly `joules`; the yield-severity
    /// peak is not recorded here, because external sensible exchange is
    /// not reaction heat (the step path still records severity on its own
    /// temperature rise, and a lump with no converted virgin — born char —
    /// has no yield book for the peak to move). Lives here, not in
    /// `fuel.rs`, for the 400-line limit (the fuel/step split pattern).
    pub fn add_sensible_j(&mut self, joules: f64) {
        self.heat_j += joules;
        self.retarget();
    }

    /// Heat to warm it one kelvin from its temperature now (J/K).
    pub fn heat_capacity_j_k(&self) -> f64 {
        self.mass_kg() * (self.enthalpy.at(self.temp_k + 1.0) - self.enthalpy.at(self.temp_k))
    }

    /// Removes `carbon_kg` of char carbon gasified by CO₂ (Boudouard,
    /// `C + CO₂ -> 2CO`, research 5.2.3) and books it like an oxidation
    /// departure: the carbon leaves at the lump's row-curve sensible
    /// enthalpy (returned, for the caller's transfer-basis correction),
    /// plus `reaction_heat_j` (signed, into the lump; negative for the
    /// endothermic Boudouard heat the lump pays) so the held sensible
    /// enthalpy changes by exactly `reaction_heat_j - departing`.
    /// Clamped at the char present (the heat scales with the carbon
    /// actually removed). The char-conversion book counts gasified
    /// carbon as converted, exactly as oxidation does.
    /// # Panics
    /// If `carbon_kg` is negative or non-finite.
    pub fn gasify(&mut self, carbon_kg: f64, reaction_heat_j: f64) -> f64 {
        assert!(
            carbon_kg >= 0.0 && carbon_kg.is_finite() && reaction_heat_j.is_finite(),
            "gasified carbon and its heat must be finite"
        );
        if carbon_kg <= 0.0 || self.char_kg <= 0.0 {
            return 0.0;
        }
        let kg = carbon_kg.min(self.char_kg);
        let h_now = self.enthalpy.at(self.temp_k);
        let departing = kg * h_now;
        let pyro_present = (self.pyro_produced_kg - self.pyro_oxidised_kg).max(0.0);
        let share = (pyro_present / self.char_kg).clamp(0.0, 1.0);
        self.pyro_oxidised_kg += kg * share;
        self.char_kg -= kg;
        self.heat_j += reaction_heat_j * (kg / carbon_kg) - departing;
        self.retarget();
        departing
    }
}

#[cfg(test)]
mod tests {
    use super::{RETARGET_T_MAX_K, RETARGET_T_MIN_K};
    use crate::fuel::FuelLump;
    use crate::fuel_tests::mat;
    use crate::heat_state::SolidHeat;

    #[test]
    fn retarget_saturates_at_the_guard_bounds_while_the_heat_book_stays_unclamped() {
        // R8 pin: the retarget bounds are a stated solver saturation
        // guard for the vanishing-mass retarget (the enthalpy curve
        // itself extrapolates linearly past its breakpoints), not
        // curve-validity limits — and the sensible-heat book is
        // never clamped, only the temperature readback saturates.
        let material = mat("charcoal_wood");
        let heat = SolidHeat {
            surface_k: 950.0,
            core_k: 950.0,
            moisture_dry: 0.0,
            charred: 1.0,
        };
        let mut lump = FuelLump::new(
            0.05,
            &heat,
            &material,
            crate::fuel::equiv_radius(0.05, material.density),
        );
        let before = lump.sensible_joules();
        lump.add_sensible_j(1.0e9);
        assert_eq!(
            lump.temperature_k(),
            RETARGET_T_MAX_K,
            "specific enthalpy past the guard saturates the readback"
        );
        let gained = lump.sensible_joules() - before;
        assert!(
            (gained - 1.0e9).abs() <= 1.0,
            "heat book unclamped: gained {gained:.1} J of the 1e9 J added"
        );
        lump.add_sensible_j(-2.0e9);
        assert_eq!(
            lump.temperature_k(),
            RETARGET_T_MIN_K,
            "negative plunge saturates at the low guard"
        );
        let lost = before + 1.0e9 - lump.sensible_joules();
        assert!(
            (lost - 2.0e9).abs() <= 1.0,
            "heat book unclamped downward: lost {lost:.1} J of the 2e9 J removed"
        );
    }
}
