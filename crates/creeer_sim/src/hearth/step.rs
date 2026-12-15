//! The hearth step (research 5.3, generalised in step 3b): ports
//! cascade, fuel lumps against their own layer's gas, booking
//! without double counting — per layer along the gas path. As an
//! inherent impl split out for the 400-line limit (the fuel/step
//! pattern); the Boudouard exchange, parcel equilibrium and output
//! finish live in `finish.rs`. Order is operator-split and stated:
//! (1) air parcel in at ambient, equal moles displaced layer to
//! layer at each layer's start-of-step state, exhaust out of the
//! last layer (open volume at ambient pressure, graphite carried
//! between layers but never exhausted, as shipped); (2) every fuel
//! lump stepped against its own layer's post-port gas (one shared
//! environment per layer this step — a Jacobi split within the
//! layer, deterministic in lump order), booked into that layer —
//! steam to H2O moles, the volatile proxy split to its species,
//! oxidised carbon to CO2 moles with the consumed O2 debited —
//! parcels entering at the lump's end-of-step temperature, the
//! bath transfer deducted from the layer; oxidation heat itself
//! stays in the solid and is never booked twice; (3) per layer in
//! `finish`: Boudouard exchange, parcel reaction, wall loss. One
//! layer (the shipped default) runs this exact arithmetic.

use super::booking::{film_coeff_m_s, volatile_parcel};
use super::strata::layer_of_fraction;
use super::{Hearth, HearthOutput, Port, series_port_flow_m3_s};
use crate::fuel::FuelEnvironment;
use creeer_chem::System;
use creeer_materials::elements::atomic_weight;
use creeer_materials::reaction::Reaction;
use creeer_materials::species::R;
use creeer_math::det;
use creeer_thermal::STEFAN_BOLTZMANN;

/// Temperature at which `moles` of `sys` hold `h_target` (J): Newton on the
/// chem enthalpy (monotone in T), damped against polynomial segment joins.
pub(crate) fn temp_from_enthalpy(sys: &System, moles: &[f64], h_target: f64, t_guess: f64) -> f64 {
    let mut t = t_guess.clamp(120.0, 8000.0);
    for _ in 0..60 {
        let err = h_target - sys.enthalpy(moles, t);
        if err.abs() <= 1e-10 * (h_target.abs() + 1.0) {
            break;
        }
        let cp = sys.heat_capacity(moles, t).max(1e-9);
        let mut next = t + err / cp;
        if !next.is_finite() || next <= 50.0 {
            next = t * 0.5;
        }
        next = next.clamp(t * 0.4, t * 2.5).clamp(80.0, 9000.0);
        if (next - t).abs() < 1e-9 * t {
            t = next;
            break;
        }
        t = next;
    }
    t
}

/// One layer's front half: moles and assembled enthalpy after ports
/// and lump booking, the post-port mix temperature the lumps traded
/// against, and the through-flow moles that entered this layer this
/// step (the Boudouard sub-parcel scale, see `finish`).
pub(super) struct Front {
    pub(super) moles: Vec<f64>,
    pub(super) h_feed: f64,
    pub(super) tg_mix: f64,
    pub(super) through_mol: f64,
}

/// Step totals booked across all layers (the shipped output books,
/// summed; layer detail rides in `Front` and the output vecs).
pub(super) struct Totals {
    pub(super) exh: Vec<f64>,
    pub(super) air_mol: f64,
    pub(super) air_h: f64,
    pub(super) exh_h: f64,
    pub(super) bath_j: f64,
    pub(super) radiation_j: f64,
    pub(super) correction_j: f64,
    pub(super) oxidised_carbon_mol: f64,
    pub(super) gasified_carbon_mol: f64,
    pub(super) steam_mol: f64,
    pub(super) volatile_mol: f64,
}

impl Hearth {
    /// Steps the hearth `dt` seconds with air inflow `air_flow_m3_s` stated
    /// at ambient conditions (the caller may derive it from a `Port`'s
    /// orifice law; the sweep rig states it directly, see the tests).
    pub fn step(&mut self, dt: f64, air_flow_m3_s: f64) -> HearthOutput {
        assert!(
            dt > 0.0 && dt.is_finite() && air_flow_m3_s >= 0.0,
            "a hearth step needs a duration and a nonnegative inflow"
        );
        let (fronts, mut totals) = self.front(dt, air_flow_m3_s);
        self.finish(fronts, &mut totals, dt)
    }

    /// Steps the hearth `dt` seconds driven by ports (research 5.5, the
    /// step-4 unified path): the stated inlet/outlet ports and buoyancy
    /// draft `draft_pa` (from the enclosure registry, recomputed on
    /// rebuild only) set the inflow through the series orifice law,
    /// then the one step path above runs. Densities are the upstream
    /// values now: ambient air in (cfg composition), outlet-layer
    /// gas out (the last layer; the parcel itself at one layer).
    pub fn step_ports(
        &mut self,
        dt: f64,
        inlet: &Port,
        outlet: &Port,
        draft_pa: f64,
    ) -> HearthOutput {
        assert!(
            dt > 0.0 && dt.is_finite() && draft_pa >= 0.0,
            "a port-driven step needs a duration and a nonnegative draft"
        );
        let sys = &self.sys;
        let (i_o2, i_n2, _, _, _, _, _) = self.indices();
        let m_air = self.cfg.oxygen_mole_fraction * sys.species[i_o2].molar_mass
            + (1.0 - self.cfg.oxygen_mole_fraction) * sys.species[i_n2].molar_mass;
        let rho_in = self.cfg.pressure_pa * m_air / (R * self.cfg.ambient_k);
        let last = self.layers.last().expect("a hearth has a layer");
        let gas_total: f64 = last.moles[..sys.gases].iter().sum();
        let rho_out = if gas_total > 0.0 {
            let mass: f64 = last.moles[..sys.gases]
                .iter()
                .zip(&sys.species[..sys.gases])
                .map(|(n, s)| n * s.molar_mass)
                .sum();
            self.cfg.pressure_pa * (mass / gas_total) / (R * last.temperature_k)
        } else {
            rho_in
        };
        let q = series_port_flow_m3_s(inlet, outlet, draft_pa, rho_in, rho_out);
        self.step(dt, q)
    }

    /// The output of a step that did not run (a sleeping enclosure,
    /// step 4): current temperatures, every flow zero. State is not
    /// touched, so a sleeping hearth is bit-identical across steps.
    pub(crate) fn idle_output(&self) -> HearthOutput {
        let bed: Vec<f64> = self.lumps.iter().map(|h| h.lump.temperature_k()).collect();
        let mean = if bed.is_empty() {
            self.gas.temperature_k
        } else {
            bed.iter().sum::<f64>() / bed.len() as f64
        };
        let (i_o2, _, i_co, _, _, _, _) = self.indices();
        HearthOutput {
            bed_temperatures_k: bed,
            bed_temperature_k: mean,
            gas_temperature_k: self.gas.temperature_k,
            exhaust_total_mol: 0.0,
            exhaust_co2_mol: 0.0,
            exhaust_co_mol: 0.0,
            exhaust_carbon_mol: 0.0,
            exhaust_oxygen_mol: 0.0,
            air_in_mol: 0.0,
            oxidised_carbon_mol: 0.0,
            gasified_carbon_mol: 0.0,
            steam_mol: 0.0,
            volatile_mol: 0.0,
            volatile_burn_mol_s: 0.0,
            smoke_proxy_mol_s: 0.0,
            radiation_j: 0.0,
            wall_loss_j: 0.0,
            air_enthalpy_j: 0.0,
            exhaust_enthalpy_j: 0.0,
            bath_transfer_j: 0.0,
            transfer_correction_j: 0.0,
            layer_gas_temperatures_k: self.layers.iter().map(|l| l.temperature_k).collect(),
            layer_co_mole_fraction: self
                .layers
                .iter()
                .map(|l| l.mole_fraction(&self.sys, i_co))
                .collect(),
            layer_o2_mole_fraction: self
                .layers
                .iter()
                .map(|l| l.mole_fraction(&self.sys, i_o2))
                .collect(),
        }
    }

    /// Retires spent lumps (virgin/char/water all spent): their sensible
    /// heat transfers into their layer's gas feed this step, so no
    /// zero-mass lump keeps a temperature in the bed mean (long-burn
    /// fix, ADR-0056 S4 addendum). Carbon is zero here by construction.
    fn retire_dead_lumps(&mut self) -> Vec<f64> {
        self.reconcile_parallel_vecs();
        let mut dead_h = vec![0.0; self.layers.len()];
        let mut i = 0;
        while i < self.lumps.len() {
            let lump = &self.lumps[i].lump;
            if lump.virgin_kg() <= 0.0 && lump.char_kg() <= 0.0 && lump.water_kg() <= 0.0 {
                dead_h[self.lump_layer(i)] += lump.sensible_joules();
                self.lumps.remove(i);
                self.lump_fractions.remove(i);
            } else {
                i += 1;
            }
        }
        dead_h
    }

    fn front(&mut self, dt: f64, air_flow_m3_s: f64) -> (Vec<Front>, Totals) {
        let dead_h = self.retire_dead_lumps();
        let (i_o2, i_n2, i_co, i_co2, i_h2o, i_h2, i_ch4) = self.indices();
        let cfg = self.cfg;
        let sys = &self.sys;
        let n_layers = self.layers.len();

        // 1. Ports cascade: air parcel in at ambient (layer 0), equal
        // moles displaced layer to layer at each layer's start-of-step
        // state, exhaust parcel out of the last layer (gases only —
        // graphite never exhausts, as shipped; internal transfers
        // carry graphite with the gas).
        let n_air = cfg.pressure_pa * air_flow_m3_s * dt / (R * cfg.ambient_k);
        let n_sp = sys.species.len();
        let mut air = vec![0.0; n_sp];
        air[i_o2] = n_air * cfg.oxygen_mole_fraction;
        air[i_n2] = n_air * (1.0 - cfg.oxygen_mole_fraction);
        let h_air = sys.enthalpy(&air, cfg.ambient_k);
        let mut in_moles = air;
        let mut in_h = h_air;
        let mut in_count = n_air;
        let mut fronts: Vec<Front> = Vec::with_capacity(n_layers);
        let mut exh = vec![0.0; n_sp];
        let mut exh_h = 0.0;
        for (i, (layer, dead)) in self.layers.iter().zip(dead_h.iter()).enumerate() {
            let tg0 = layer.temperature_k;
            let h0 = sys.enthalpy(&layer.moles, tg0);
            let n_tot = layer.gas_moles(sys);
            let out_count = in_count.min(n_tot);
            let frac = if n_tot > 0.0 { out_count / n_tot } else { 0.0 };
            let upto = if i + 1 == n_layers { sys.gases } else { n_sp };
            let mut parcel_out = vec![0.0; n_sp];
            for (j, p) in parcel_out.iter_mut().enumerate().take(upto) {
                *p = layer.moles[j] * frac;
            }
            let h_out = sys.enthalpy(&parcel_out, tg0);
            let mut moles: Vec<f64> = layer
                .moles
                .iter()
                .zip(&parcel_out)
                .map(|(n, e)| n - e)
                .collect();
            for (m, a) in moles.iter_mut().zip(&in_moles) {
                *m += *a;
            }
            let h_feed = h0 - h_out + in_h + dead;
            let tg_mix = temp_from_enthalpy(sys, &moles, h_feed, tg0);
            fronts.push(Front {
                moles,
                h_feed,
                tg_mix,
                through_mol: in_count,
            });
            if i + 1 == n_layers {
                exh = parcel_out;
                exh_h = h_out;
            } else {
                in_moles = parcel_out;
                in_h = h_out;
                in_count = out_count;
            }
        }
        let mut totals = Totals {
            exh,
            air_mol: n_air,
            air_h: h_air,
            exh_h,
            bath_j: 0.0,
            radiation_j: 0.0,
            correction_j: 0.0,
            oxidised_carbon_mol: 0.0,
            gasified_carbon_mol: 0.0,
            steam_mol: 0.0,
            volatile_mol: 0.0,
        };

        // 2+3. Fuel lumps against their own layer, booking into it.
        let lump_layer: Vec<usize> = (0..self.lumps.len())
            .map(|k| layer_of_fraction(self.lump_fractions[k], n_layers))
            .collect();
        let m_c = atomic_weight(6) * 1e-3;
        let reaction: &Reaction = &self.reaction;
        for (li, front) in fronts.iter_mut().enumerate() {
            let tg_mix = front.tg_mix;
            let gas_total: f64 = front.moles[..sys.gases].iter().sum();
            let x_o2 = if gas_total > 0.0 {
                front.moles[i_o2] / gas_total
            } else {
                0.0
            };
            let c_o2 = x_o2 * cfg.pressure_pa / (R * tg_mix);
            let q_hot = (n_air / dt) * R * tg_mix / cfg.pressure_pa;
            let v_super = q_hot / cfg.bed_cross_section_m2;
            let gas_mass: f64 = front.moles[..sys.gases]
                .iter()
                .zip(&sys.species[..sys.gases])
                .map(|(n, s)| n * s.molar_mass)
                .sum();
            let cp_mass = if gas_mass > 0.0 {
                sys.heat_capacity(&front.moles, tg_mix) / gas_mass
            } else {
                0.0
            };
            let rho_gas = if gas_total > 0.0 {
                gas_mass * cfg.pressure_pa / (gas_total * R * tg_mix)
            } else {
                0.0
            };
            for (k, hl) in self.lumps.iter_mut().enumerate() {
                if lump_layer[k] != li {
                    continue;
                }
                let tb = hl.lump.temperature_k();
                let q_rad_w = self.emissivity
                    * STEFAN_BOLTZMANN
                    * hl.radiation_area_m2
                    * (det::pow(tb, 4.0) - det::pow(cfg.ambient_k, 4.0));
                let kc = film_coeff_m_s(v_super * hl.velocity_scale, 2.0 * hl.radius_m, tg_mix);
                // Heat/mass analogy (Lewis number ~1 for gases, stated):
                // h = kc * rho * cp; link over the particle surface.
                let area_p = 4.0 * std::f64::consts::PI * hl.radius_m * hl.radius_m;
                let g_link = kc * rho_gas * cp_mass * area_p;
                let env = FuelEnvironment {
                    bath_k: tg_mix,
                    conductance_w_per_k: g_link,
                    imposed_heat_w: -q_rad_w,
                    oxygen_conc_mol_m3: c_o2,
                    film_m_s: kc,
                };
                let out = hl.lump.step(reaction, &env, dt);
                let bath_j = g_link * (tg_mix - tb) * dt;
                totals.bath_j += bath_j;
                totals.radiation_j += q_rad_w * dt;

                let t_entry = out.temperature_k;
                let v = out.volatile_species;
                let e = out.volatile_elements;
                let (mut parcel, v_mol) = volatile_parcel(
                    sys,
                    (e.carbon, e.hydrogen, e.oxygen, e.nitrogen),
                    (v.co, v.co2, v.h2o, v.h2, v.ch4, v.n2),
                    i_co,
                    i_co2,
                    i_h2o,
                    i_h2,
                    i_ch4,
                    i_n2,
                    i_o2,
                    self.idx_cgr,
                );
                let n_steam = out.water_kg / sys.species[i_h2o].molar_mass;
                parcel[i_h2o] += n_steam;
                for (m, p) in front.moles.iter_mut().zip(&parcel) {
                    *m += *p;
                }
                // Oxidised carbon booked against the O2 this layer
                // actually holds now (minor 3, per layer): CO2 first
                // (1 O2 per C), then CO (1/2 O2 per C), then graphite
                // (none) — carbon and oxygen atoms both conserved.
                let n_c = out.carbon_oxidised_kg / m_c;
                let avail = front.moles[i_o2].max(0.0);
                let co2_n = n_c.min(avail);
                let rem_c = n_c - co2_n;
                let co_n = rem_c.min(2.0 * (avail - co2_n));
                let cgr_n = rem_c - co_n;
                let debit = co2_n + 0.5 * co_n;
                let mut ox = vec![0.0; n_sp];
                ox[i_co2] = co2_n;
                ox[i_co] = co_n;
                ox[self.idx_cgr] = cgr_n;
                let parcel_h = sys.enthalpy(&parcel, t_entry) + sys.enthalpy(&ox, t_entry);
                let debit_h = debit * sys.species[i_o2].h(tg_mix);
                for (m, p) in front.moles.iter_mut().zip(&ox) {
                    *m += *p;
                }
                front.moles[i_o2] -= debit;
                front.h_feed += parcel_h - debit_h - bath_j;
                totals.correction_j +=
                    out.reaction_heat_j() - out.latent_heat_j - out.departing_sensible_j
                        + (parcel_h - debit_h);
                totals.oxidised_carbon_mol += n_c;
                totals.steam_mol += n_steam;
                totals.volatile_mol += v_mol;
            }
        }
        (fronts, totals)
    }
}
