//! The hearth step (research 5.3, generalised in step 3b), per layer
//! along the gas path, operator-split and stated: (1) air parcel in at
//! ambient, inlet moles displaced layer to layer at each layer's
//! start-of-step state (graphite carried between layers, never
//! exhausted); (2) fuel lumps stepped against their layer's post-port
//! gas (shared environment per layer, Jacobi), booked into it — parcels
//! at lump end temperature, bath transfer deducted, oxidation heat
//! stays in the solid; (3) in `finish`: Boudouard exchange, parcel
//! equilibrium and wall loss per layer. One layer runs this arithmetic.

use super::booking::{film_coeff_m_s, volatile_parcel};
use super::strata::layer_of_fraction;
use super::{Hearth, HearthOutput};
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
    pub(super) volatile_elements_kg: f64,
    pub(super) ash_retired_kg: f64,
    /// The layers lie along one gas path (else side by side).
    pub(super) in_series: bool,
}

/// How air passes the layers (m3/s at ambient conditions).
#[derive(Clone, Copy)]
enum Air<'a> {
    /// Through each layer in turn, inlet to outlet.
    Series(f64),
    /// Each layer draws its own and exhausts it by itself (a heap's slabs).
    Beside(&'a [f64]),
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
        let (fronts, mut totals) = self.front(dt, Air::Series(air_flow_m3_s));
        self.finish(fronts, &mut totals, dt)
    }

    /// Steps the hearth `dt` seconds with its layers side by side, layer
    /// `i` drawing `air_flows_m3_s[i]` of outside air (ADR-0127).
    pub fn step_beside(&mut self, dt: f64, air_flows_m3_s: &[f64]) -> HearthOutput {
        assert!(
            dt > 0.0
                && dt.is_finite()
                && air_flows_m3_s.len() == self.layers.len()
                && air_flows_m3_s.iter().all(|q| *q >= 0.0),
            "a hearth step needs a duration and an inflow for each layer"
        );
        let (fronts, mut totals) = self.front(dt, Air::Beside(air_flows_m3_s));
        self.finish(fronts, &mut totals, dt)
    }

    /// Retires spent lumps (virgin/char/water all spent): their sensible
    /// heat transfers into their layer's gas feed this step, so no
    /// zero-mass lump keeps a temperature in the bed mean (long-burn
    /// fix, ADR-0056 S4 addendum), and their ash mass lands in the
    /// hearth ash sink (`ash_kg`) — never silently dropped (Law 3,
    /// round-1 blocker fix). Carbon is zero here by construction.
    /// Returns (per-layer heat, ash retired this step in kg).
    fn retire_dead_lumps(&mut self) -> (Vec<f64>, f64) {
        self.reconcile_parallel_vecs();
        let mut dead_h = vec![0.0; self.layers.len()];
        let mut ash_retired = 0.0f64;
        let mut i = 0;
        while i < self.lumps.len() {
            let lump = &self.lumps[i].lump;
            if lump.virgin_kg() <= 0.0 && lump.char_kg() <= 0.0 && lump.water_kg() <= 0.0 {
                dead_h[self.lump_layer(i)] += lump.sensible_joules();
                ash_retired += lump.ash_kg();
                self.lumps.remove(i);
                self.lump_fractions.remove(i);
            } else {
                i += 1;
            }
        }
        self.ash_kg += ash_retired;
        (dead_h, ash_retired)
    }

    fn front(&mut self, dt: f64, flow: Air<'_>) -> (Vec<Front>, Totals) {
        let (dead_h, ash_retired) = self.retire_dead_lumps();
        let (i_o2, i_n2, i_co, i_co2, i_h2o, i_h2, i_ch4) = self.indices();
        let cfg = self.cfg;
        let sys = &self.sys;
        let n_layers = self.layers.len();

        // 1. Ports cascade: air parcel in at ambient (layer 0), equal
        // moles displaced layer to layer at each layer's start-of-step
        // state, exhaust parcel out of the last layer (gases only —
        // graphite never exhausts, as shipped; internal transfers
        // carry graphite with the gas).
        let n_sp = sys.species.len();
        let parcel_in = |air_flow_m3_s: f64| {
            let n_air = cfg.pressure_pa * air_flow_m3_s * dt / (R * cfg.ambient_k);
            let mut air = vec![0.0; n_sp];
            air[i_o2] = n_air * cfg.oxygen_mole_fraction;
            air[i_n2] = n_air * (1.0 - cfg.oxygen_mole_fraction);
            let h_air = sys.enthalpy(&air, cfg.ambient_k);
            (air, h_air, n_air)
        };
        let (mut in_moles, mut in_h, mut in_count) = match flow {
            Air::Series(q) => parcel_in(q),
            Air::Beside(q) => parcel_in(q[0]),
        };
        let (mut h_air, mut n_air) = (in_h, in_count);
        let mut fronts: Vec<Front> = Vec::with_capacity(n_layers);
        let mut exh = vec![0.0; n_sp];
        let mut exh_h = 0.0;
        for (i, (layer, dead)) in self.layers.iter().zip(dead_h.iter()).enumerate() {
            let tg0 = layer.temperature_k;
            let h0 = sys.enthalpy(&layer.moles, tg0);
            let n_tot = layer.gas_moles(sys);
            let out_count = in_count.min(n_tot);
            let frac = if n_tot > 0.0 { out_count / n_tot } else { 0.0 };
            let leaves = i + 1 == n_layers || matches!(flow, Air::Beside(_));
            let upto = if leaves { sys.gases } else { n_sp };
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
            if leaves {
                if let Air::Beside(q) = flow {
                    for (e, p) in exh.iter_mut().zip(&parcel_out) {
                        *e += *p;
                    }
                    exh_h += h_out;
                    if let Some(q) = q.get(i + 1) {
                        (in_moles, in_h, in_count) = parcel_in(*q);
                        h_air += in_h;
                        n_air += in_count;
                    }
                } else {
                    exh = parcel_out;
                    exh_h = h_out;
                }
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
            volatile_elements_kg: 0.0,
            ash_retired_kg: ash_retired,
            in_series: matches!(flow, Air::Series(_)),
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
            let per_share = cfg.pressure_pa / (R * tg_mix);
            let (n_through, section) = match flow {
                Air::Series(_) => (n_air, cfg.bed_cross_section_m2),
                #[allow(clippy::cast_precision_loss)]
                Air::Beside(_) => (
                    front.through_mol,
                    cfg.bed_cross_section_m2 / n_layers as f64,
                ),
            };
            let q_hot = (n_through / dt) * R * tg_mix / cfg.pressure_pa;
            let v_super = q_hot / section;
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
            // Side by side, air rises past the layer's lumps in turn: each
            // meets what those before it left. In series the layer is mixed.
            let mut passing = front.through_mol * cfg.oxygen_mole_fraction;
            for (k, hl) in self.lumps.iter_mut().enumerate() {
                if lump_layer[k] != li {
                    continue;
                }
                let c_o2 = per_share
                    * match flow {
                        Air::Beside(_) if front.through_mol > 0.0 => {
                            passing / front.through_mol
                        }
                        _ => x_o2,
                    };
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
                passing = (passing - debit).max(0.0);
                front.h_feed += parcel_h - debit_h - bath_j;
                totals.correction_j +=
                    out.reaction_heat_j() - out.latent_heat_j - out.departing_sensible_j
                        + (parcel_h - debit_h);
                totals.oxidised_carbon_mol += n_c;
                totals.steam_mol += n_steam;
                totals.volatile_mol += v_mol;
                totals.volatile_elements_kg += e.carbon + e.hydrogen + e.oxygen + e.nitrogen;
            }
        }
        (fronts, totals)
    }
}
