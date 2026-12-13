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
//! on the parcel at its assembled enthalpy (parcel equilibrium, or the
//! spike `Reactor`); (5) wall loss deducted, the final gas temperature
//! solved from the target enthalpy at the reacted composition.

use super::{Hearth, HearthOutput, STEFAN_BOLTZMANN, carbon_moles};
use crate::fuel::FuelEnvironment;
use creeer_chem::System;
use creeer_chem::{Fixed, equilibrate};
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::R;
use creeer_math::det;

/// Kinematic viscosity and O2-in-air diffusivity at `t` (m2/s), from their
/// 293 K values (1.6e-5 and 2.0e-5, Incropera air tables) scaled by the
/// kinetic-theory exponents (nu ~ T^1.7, D ~ T^1.75): standard property
/// scalings, stated here once.
fn air_transport(t: f64) -> (f64, f64) {
    let ratio = t / 293.15;
    (
        1.6e-5 * det::pow(ratio, 1.7),
        2.0e-5 * det::pow(ratio, 1.75),
    )
}

/// Packed-bed film coefficient (m/s) at a particle of diameter `d_p` in a
/// superficial velocity `v` (m/s): Wakao-Kaguei, `Sh = 2 + 1.1 Re^0.6
/// Sc^(1/3)` (Incropera's packed-bed correlation; the `Sh = 2` stagnant
/// sphere limit at no flow). Re on superficial velocity and particle size.
fn film_coeff_m_s(v_super: f64, d_p: f64, t_gas: f64) -> f64 {
    let (nu, diff) = air_transport(t_gas);
    let re = v_super * d_p / nu;
    let sc = nu / diff;
    let sh = if re > 0.0 {
        2.0 + 1.1 * det::pow(re, 0.6) * det::pow(sc, 1.0 / 3.0)
    } else {
        2.0
    };
    sh * diff / d_p
}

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

/// The shared front half of a step (identical for both spike methods):
/// everything before the gas reaction itself.
struct Front {
    moles: Vec<f64>,
    h_feed: f64,
    tg_mix: f64,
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
        match self.method {
            super::GasMethod::Parcel => self.finish_parcel(front, dt),
            super::GasMethod::Reactor => self.finish_reactor(front, dt),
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
        for j in 0..sys.gases {
            exh[j] = self.gas.moles[j] * frac;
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
        for j in 0..sys.species.len() {
            moles[j] += air[j];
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
        let m_o2 = 2.0 * atomic_weight(8) * 1e-3;
        let n_sp = sys.species.len();
        let a_rad_i = cfg.exposed_radiation_area_m2 / self.lumps.len() as f64;
        let reaction = &self.reaction;
        let mut bath_total = 0.0;
        let mut radiation_j = 0.0;
        let mut correction_j = 0.0;
        let mut oxidised = 0.0;
        let mut steam = 0.0;
        let mut volatile = 0.0;
        for hl in &mut self.lumps {
            let tb = hl.lump.temperature_k();
            let q_rad_w =
                self.emissivity * STEFAN_BOLTZMANN * a_rad_i * (det::pow(tb, 4.0) - det::pow(cfg.ambient_k, 4.0));
            let kc = film_coeff_m_s(v_super, 2.0 * hl.radius_m, tg_mix);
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
            let mut parcel = vec![0.0; n_sp];
            let n_co2 = out.carbon_oxidised_kg / m_c;
            parcel[i_co2] += n_co2;
            let n_steam = out.water_kg / sys.species[i_h2o].molar_mass;
            parcel[i_h2o] += n_steam;
            let v = out.volatile_species;
            let feeds = [
                (v.co, i_co),
                (v.co2, i_co2),
                (v.h2o, i_h2o),
                (v.h2, i_h2),
                (v.ch4, i_ch4),
                (v.n2, i_n2),
            ];
            let mut v_mol = 0.0;
            for (kg, j) in feeds {
                let n = kg / sys.species[j].molar_mass;
                parcel[j] += n;
                v_mol += n;
            }
            // Oxygen the bed consumed leaves the gas; clamped at what the
            // parcel holds (the lump saw the start-of-step concentration —
            // the split's stated limit, seen only as the parcel empties).
            let debit = (out.oxygen_consumed_kg / m_o2).min(moles[i_o2].max(0.0));
            let parcel_h = sys.enthalpy(&parcel, t_entry);
            let debit_h = debit * sys.species[i_o2].h(tg_mix);
            for j in 0..n_sp {
                moles[j] += parcel[j];
            }
            moles[i_o2] -= debit;
            h_feed += parcel_h - debit_h - bath_j;
            correction_j += out.reaction_heat_j() - out.latent_heat_j
                - out.departing_sensible_j
                + (parcel_h - debit_h);
            oxidised += n_co2;
            steam += n_steam;
            volatile += v_mol;
        }
        Front {
            moles,
            h_feed,
            tg_mix,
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
            Fixed::Hp {
                h: front.h_feed,
                p,
            },
            self.warm.as_ref().map(|(m, t)| (m.as_slice(), *t)),
        )
        .or_else(|_| {
            equilibrate(
                &self.sys,
                &front.moles,
                Fixed::Hp {
                    h: front.h_feed,
                    p,
                },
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
        self.warm = Some((eq.moles, tg));
        self.output(&front, q_wall, dt)
    }

    fn finish_reactor(&mut self, front: Front, dt: f64) -> HearthOutput {
        // Spike only: the same parcels into a constant-pressure BDF2
        // reactor with fast global gas reactions (research 5.2 item 4,
        // sub-second above ~900 C, 5.3), wall+bath through its power, a
        // backward-Euler restart each step (the parcel jump resets its
        // BDF2 history). Booked joules mirror the parcel path's output.
        self.ensure_spike_reactor();
        let q_wall = self.cfg.wall_conductance_w_per_k * (front.tg_mix - self.cfg.ambient_k) * dt;
        let r = self.spike_reactor.as_mut().expect("spike reactor built");
        r.moles = front.moles.clone();
        r.t = front.tg_mix;
        r.power = (-front.bath_j - q_wall) / dt;
        r.restart();
        r.step(&self.sys, dt);
        self.gas.moles = r.moles.clone();
        self.gas.temperature_k = r.t;
        self.warm = None;
        self.output(&front, q_wall, dt)
    }

    fn ensure_spike_reactor(&mut self) {
        if self.spike_reactor.is_some() {
            return;
        }
        let mk = |reactants: &[(&str, f64)], products: &[(&str, f64)], a: f64, ea: f64| {
            creeer_chem::kinetics::Reaction::new(&self.sys, reactants, products, a, 0.0, ea)
                .expect("spike gas reaction balances")
        };
        let reactions = vec![
            mk(&[("CO", 1.0), ("O2", 0.5)], &[("CO2", 1.0)], 5e9, 150_000.0),
            mk(&[("H2", 1.0), ("O2", 0.5)], &[("H2O", 1.0)], 5e9, 120_000.0),
            mk(
                &[("CH4", 1.0), ("O2", 2.0)],
                &[("CO2", 1.0), ("H2O", 2.0)],
                1e10,
                180_000.0,
            ),
            mk(
                &[("CO", 1.0), ("H2O", 1.0)],
                &[("CO2", 1.0), ("H2", 1.0)],
                1e8,
                100_000.0,
            ),
        ];
        self.spike_reactor = Some(creeer_chem::reactor::Reactor::new(
            &self.sys,
            self.gas.moles.clone(),
            self.gas.temperature_k,
            creeer_chem::reactor::Holding::Pressure(self.cfg.pressure_pa),
            reactions,
        ));
    }

    fn output(&self, front: &Front, q_wall: f64, dt: f64) -> HearthOutput {
        let (i_o2, _, i_co, i_co2, _, i_h2, i_ch4) = self.indices();
        let _ = i_o2;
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
            air_in_mol: front.air_mol,
            oxidised_carbon_mol: front.oxidised_carbon_mol,
            steam_mol: front.steam_mol,
            volatile_mol: front.volatile_mol,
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
