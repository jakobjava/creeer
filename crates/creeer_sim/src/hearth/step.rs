//! The hearth step (research 5.3): ports, fuel lumps against the gas,
//! booking without double counting, parcel reaction, losses — as an
//! inherent impl split out for the 400-line limit (the fuel/step pattern).
//! Order is operator-split and stated: (1) air parcel in at ambient and
//! exhaust parcel out at the current gas temperature, an equal number of
//! moles displaced (open volume at ambient pressure); (2) every fuel lump
//! stepped against the post-port gas (same environment for all lumps in
//! the step — a Jacobi split, deterministic in lump order); (3) each
//! `StepOutput` booked into the gas parcel — steam to H2O moles, the
//! volatile proxy split to its species, oxidised carbon to CO2 moles with
//! the consumed O2 debited — parcels entering at the lump's end-of-step
//! temperature, the bath transfer deducted from the gas; oxidation heat
//! itself stays in the solid and is never booked twice; (4) gas chemistry
//! by parcel equilibrium at the assembled enthalpy; (5) wall loss deducted,
//! the final gas temperature solved from the target enthalpy at the reacted
//! composition.

use super::booking::{film_coeff_m_s, volatile_parcel};
use super::{Hearth, HearthOutput, Port, carbon_moles, oxygen_moles, series_port_flow_m3_s};
use crate::fuel::FuelEnvironment;
use creeer_chem::System;
use creeer_chem::{Fixed, equilibrate};
use creeer_materials::elements::atomic_weight;
use creeer_materials::reaction::Reaction;
use creeer_materials::species::R;
use creeer_math::det;
use creeer_thermal::STEFAN_BOLTZMANN;

/// Temperature at which `moles` of `sys` hold `h_target` (J): Newton on the
/// chem enthalpy (monotone in T), damped against polynomial segment joins.
fn temp_from_enthalpy(sys: &System, moles: &[f64], h_target: f64, t_guess: f64) -> f64 {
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

/// The front half of a step, before the parcel reaction:
/// everything before the gas reaction itself.
struct Front {
    moles: Vec<f64>,
    h_feed: f64,
    bath_j: f64,
    radiation_j: f64,
    correction_j: f64,
    exh: Vec<f64>,
    air_mol: f64,
    air_h: f64,
    exh_h: f64,
    oxidised_carbon_mol: f64,
    steam_mol: f64,
    volatile_mol: f64,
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
        let front = self.front(dt, air_flow_m3_s);
        self.finish_parcel(front, dt)
    }

    /// Steps the hearth `dt` seconds driven by ports (research 5.5, the
    /// step-4 unified path): the stated inlet/outlet ports and buoyancy
    /// draft `draft_pa` (from the enclosure registry, recomputed on
    /// rebuild only) set the inflow through the series orifice law,
    /// then the one step path above runs. Densities are the upstream
    /// values now: ambient air in (cfg composition), parcel gas out.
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
        let gas_total: f64 = self.gas.moles[..sys.gases].iter().sum();
        let rho_out = if gas_total > 0.0 {
            let mass: f64 = self.gas.moles[..sys.gases]
                .iter()
                .zip(&sys.species[..sys.gases])
                .map(|(n, s)| n * s.molar_mass)
                .sum();
            self.cfg.pressure_pa * (mass / gas_total) / (R * self.gas.temperature_k)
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
        let mean = bed.iter().sum::<f64>() / bed.len() as f64;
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
        }
    }

    fn front(&mut self, dt: f64, air_flow_m3_s: f64) -> Front {
        let (i_o2, i_n2, i_co, i_co2, i_h2o, i_h2, i_ch4) = self.indices();
        let cfg = self.cfg;
        let sys = &self.sys;
        let tg0 = self.gas.temperature_k;
        let h0 = sys.enthalpy(&self.gas.moles, tg0);

        // 1. Ports: air parcel in at ambient, exhaust parcel out (equal
        // moles displaced) at the current gas state, well mixed.
        let n_air = cfg.pressure_pa * air_flow_m3_s * dt / (R * cfg.ambient_k);
        let n_tot = self.gas.gas_moles(sys);
        let frac = if n_tot > 0.0 {
            (n_air / n_tot).min(1.0)
        } else {
            0.0
        };
        let mut exh = vec![0.0; sys.species.len()];
        for (j, e) in exh.iter_mut().enumerate().take(sys.gases) {
            *e = self.gas.moles[j] * frac;
        }
        let h_exh = sys.enthalpy(&exh, tg0);
        let mut moles: Vec<f64> = self
            .gas
            .moles
            .iter()
            .zip(&exh)
            .map(|(n, e)| n - e)
            .collect();
        let mut air = vec![0.0; sys.species.len()];
        air[i_o2] = n_air * cfg.oxygen_mole_fraction;
        air[i_n2] = n_air * (1.0 - cfg.oxygen_mole_fraction);
        let h_air = sys.enthalpy(&air, cfg.ambient_k);
        for (m, a) in moles.iter_mut().zip(&air) {
            *m += *a;
        }
        let mut h_feed = h0 - h_exh + h_air;
        let tg_mix = temp_from_enthalpy(sys, &moles, h_feed, tg0);

        // Gas state the lumps trade against this step.
        let gas_total: f64 = moles[..sys.gases].iter().sum();
        let x_o2 = if gas_total > 0.0 {
            moles[i_o2] / gas_total
        } else {
            0.0
        };
        let c_o2 = x_o2 * cfg.pressure_pa / (R * tg_mix);
        let q_hot = (n_air / dt) * R * tg_mix / cfg.pressure_pa;
        let v_super = q_hot / cfg.bed_cross_section_m2;
        let gas_mass: f64 = moles[..sys.gases]
            .iter()
            .zip(&sys.species[..sys.gases])
            .map(|(n, s)| n * s.molar_mass)
            .sum();
        let cp_mass = if gas_mass > 0.0 {
            sys.heat_capacity(&moles, tg_mix) / gas_mass
        } else {
            0.0
        };
        // rho = p * M_mean / (R T) with M_mean = gas_mass / gas_total.
        let rho_gas = if gas_total > 0.0 {
            gas_mass * cfg.pressure_pa / (gas_total * R * tg_mix)
        } else {
            0.0
        };

        // 2+3. Fuel lumps against the gas, booking into the parcel.
        let m_c = atomic_weight(6) * 1e-3;
        let n_sp = sys.species.len();
        let reaction: &Reaction = &self.reaction;
        let mut bath_total = 0.0;
        let mut radiation_j = 0.0;
        let mut correction_j = 0.0;
        let mut oxidised = 0.0;
        let mut steam = 0.0;
        let mut volatile = 0.0;
        for hl in &mut self.lumps {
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
            bath_total += bath_j;
            radiation_j += q_rad_w * dt;

            let t_entry = out.temperature_k;
            // Volatiles + steam enter by the exact element book (minor 1):
            // secondary-loss carbon is in `volatile_elements`, never in
            // the rounded proxy split alone.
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
            for (m, p) in moles.iter_mut().zip(&parcel) {
                *m += *p;
            }
            // Oxidised carbon booked against the O2 the parcel actually
            // holds now (minor 3): CO2 first (1 O2 per C), then CO
            // (1/2 O2 per C), then graphite (none) — carbon and oxygen
            // atoms both conserved whatever the lump oxidised against
            // the start-of-step concentration. The debit is exactly the
            // O2 the booked products carry, never clamped short of it.
            let n_c = out.carbon_oxidised_kg / m_c;
            let avail = moles[i_o2].max(0.0);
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
            for (m, p) in moles.iter_mut().zip(&ox) {
                *m += *p;
            }
            moles[i_o2] -= debit;
            h_feed += parcel_h - debit_h - bath_j;
            correction_j += out.reaction_heat_j() - out.latent_heat_j - out.departing_sensible_j
                + (parcel_h - debit_h);
            oxidised += n_c;
            steam += n_steam;
            volatile += v_mol;
        }
        Front {
            moles,
            h_feed,
            bath_j: bath_total,
            radiation_j,
            correction_j,
            exh,
            air_mol: n_air,
            air_h: h_air,
            exh_h: h_exh,
            oxidised_carbon_mol: oxidised,
            steam_mol: steam,
            volatile_mol: volatile,
        }
    }

    fn finish_parcel(&mut self, front: Front, dt: f64) -> HearthOutput {
        let p = self.cfg.pressure_pa;
        let eq = equilibrate(
            &self.sys,
            &front.moles,
            Fixed::Hp { h: front.h_feed, p },
            self.warm.as_ref().map(|(m, t)| (m.as_slice(), *t)),
        )
        .or_else(|_| {
            equilibrate(
                &self.sys,
                &front.moles,
                Fixed::Hp { h: front.h_feed, p },
                None,
            )
        })
        .unwrap_or_else(|e| panic!("hearth parcel equilibrium failed: {e}"));
        // 5. Wall loss after mixing (research 5.3): deduct, then solve the
        // temperature at the reacted composition — which also pins the
        // enthalpy exactly, whatever tolerance the equilibrium stopped at.
        let q_wall = self.cfg.wall_conductance_w_per_k * (eq.t - self.cfg.ambient_k) * dt;
        let tg = temp_from_enthalpy(&self.sys, &eq.moles, front.h_feed - q_wall, eq.t);
        self.gas.moles = eq.moles.clone();
        self.gas.temperature_k = tg;
        // The parcel breathes at constant pressure: its volume follows
        // n*T/p every step (minor 5), graphite excluded from the gas.
        self.gas.volume_m3 = self.gas.gas_moles(&self.sys) * R * tg / p;
        self.warm = Some((eq.moles, tg));
        self.output(&front, q_wall, dt)
    }

    fn output(&self, front: &Front, q_wall: f64, dt: f64) -> HearthOutput {
        let (_, _, i_co, i_co2, _, i_h2, i_ch4) = self.indices();
        let bed: Vec<f64> = self.lumps.iter().map(|h| h.lump.temperature_k()).collect();
        let mean = bed.iter().sum::<f64>() / bed.len() as f64;
        let unburned = front.exh[i_co] + front.exh[i_ch4] + front.exh[i_h2];
        HearthOutput {
            bed_temperatures_k: bed,
            bed_temperature_k: mean,
            gas_temperature_k: self.gas.temperature_k,
            exhaust_total_mol: front.exh[..self.sys.gases].iter().sum(),
            exhaust_co2_mol: front.exh[i_co2],
            exhaust_co_mol: front.exh[i_co],
            exhaust_carbon_mol: carbon_moles(&self.sys, &front.exh),
            exhaust_oxygen_mol: oxygen_moles(&self.sys, &front.exh),
            air_in_mol: front.air_mol,
            oxidised_carbon_mol: front.oxidised_carbon_mol,
            steam_mol: front.steam_mol,
            volatile_mol: front.volatile_mol,
            volatile_burn_mol_s: front.volatile_mol / dt,
            smoke_proxy_mol_s: (front.exh[..self.sys.gases].iter().sum::<f64>() + unburned) / dt,
            radiation_j: front.radiation_j,
            wall_loss_j: q_wall,
            air_enthalpy_j: front.air_h,
            exhaust_enthalpy_j: front.exh_h,
            bath_transfer_j: front.bath_j,
            transfer_correction_j: front.correction_j,
        }
    }
}
