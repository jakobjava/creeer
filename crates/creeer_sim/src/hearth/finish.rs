//! The hearth step finish (step 3b): per-layer Boudouard exchange,
//! parcel equilibrium, wall loss, aggregate sync and the output
//! book. Split from `step.rs` for the 400-line limit.

use super::step::{Front, Totals, temp_from_enthalpy};
use super::{Hearth, HearthOutput, Port, carbon_moles, oxygen_moles, series_port_flow_m3_s};
use creeer_chem::System;
use creeer_chem::{Fixed, equilibrate};

/// Largest element imbalance (mol of atoms, scaled by 1 + feed
/// element moles) between an equilibrium result and its feed.
fn element_imbalance(sys: &System, feed: &[f64], moles: &[f64]) -> f64 {
    let mut worst = 0.0f64;
    for row in &sys.atoms {
        let feed_e: f64 = row.iter().zip(feed).map(|(a, n)| a * n).sum();
        let got_e: f64 = row.iter().zip(moles).map(|(a, n)| a * n).sum();
        worst = worst.max((got_e - feed_e).abs() / (1.0 + feed_e.abs()));
    }
    worst
}
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::R;

impl Hearth {
    /// (3) per layer: Boudouard exchange against the layer's char,
    /// parcel equilibrium, wall loss; then the aggregate sync and
    /// the shipped output book (layer vecs added).
    pub(super) fn finish(
        &mut self,
        fronts: Vec<Front>,
        totals: &mut Totals,
        dt: f64,
    ) -> HearthOutput {
        let p = self.cfg.pressure_pa;
        let n_layers = fronts.len();
        // Round-1 contract: the Boudouard exchange is opt-in to
        // stratified configs only. The polish below is NOT gated:
        // measured, it moves no 1-layer peak past the 2 K band
        // (ADR-0065 decision 4). At one layer the finish otherwise
        // runs the shipped parcel step.
        let stratified = n_layers > 1 && totals.in_series;
        let mut wall_total = 0.0;
        for (li, front) in fronts.into_iter().enumerate() {
            let mut front = front;
            if stratified {
                self.boudouard(&mut front, li, totals);
            }
            let hp = Fixed::Hp { h: front.h_feed, p };
            let warm = self.warm_layers[li]
                .as_ref()
                .map(|(m, t)| (m.as_slice(), *t));
            let eq = equilibrate(&self.sys, &front.moles, hp, warm)
                .or_else(|_| equilibrate(&self.sys, &front.moles, hp, None))
                .or_else(|_| {
                    // Cold retry ladder (only on failure; the shipped
                    // warm path above is unchanged): fix T at the mix
                    // temperature first, then warm-start Hp from it; if
                    // Hp still refuses, the Tp composition stands and
                    // the temperature solve below pins the enthalpy at
                    // it (thin-layer feeds at N=8 reach this rung).
                    let tp = equilibrate(
                        &self.sys,
                        &front.moles,
                        Fixed::Tp { t: front.tg_mix, p },
                        None,
                    )?;
                    equilibrate(&self.sys, &front.moles, hp, Some((&tp.moles, tp.t))).or(Ok::<
                        _,
                        String,
                    >(
                        tp
                    ))
                })
                .unwrap_or_else(|e| panic!("hearth parcel equilibrium failed: {e}"));
            // Element-residual polish (only when measurable): the
            // solver stops at its Newton tolerance, and over thousands
            // of layer solves the per-solve element residuals bias-accumulate
            // in the ledgers (measured step 3b). One warm restart from
            // the solution tightens it where it can; a worse restart
            // is discarded. Successful first solves are untouched.
            let eq = if element_imbalance(&self.sys, &front.moles, &eq.moles) > 1e-12 {
                match equilibrate(&self.sys, &front.moles, hp, Some((&eq.moles, eq.t))) {
                    Ok(eq2)
                        if element_imbalance(&self.sys, &front.moles, &eq2.moles)
                            < element_imbalance(&self.sys, &front.moles, &eq.moles) =>
                    {
                        eq2
                    }
                    _ => eq,
                }
            } else {
                eq
            };
            // Wall loss after mixing (research 5.3), the stated
            // conductance split equally over the equal volume shares
            // (one layer: the shipped book exactly).
            let q_wall = (self.cfg.wall_conductance_w_per_k / n_layers as f64)
                * (eq.t - self.cfg.ambient_k)
                * dt;
            wall_total += q_wall;
            let tg = temp_from_enthalpy(&self.sys, &eq.moles, front.h_feed - q_wall, eq.t);
            let layer = &mut self.layers[li];
            layer.moles = eq.moles.clone();
            layer.temperature_k = tg;
            layer.pressure_pa = p;
            layer.volume_m3 = layer.gas_moles(&self.sys) * R * tg / p;
            self.warm_layers[li] = Some((eq.moles, tg));
        }
        self.sync_aggregate();
        self.output(totals, wall_total, dt)
    }

    /// Boudouard exchange (`C + CO2 -> 2CO`, research 5.2.3, ADR-0065
    /// step-3b decision 4): the CO-forming extent of the through-flow
    /// sub-parcel at fixed Tp in the subset {CO, CO2, N2, C(gr)} fed
    /// the layer's full char carbon, net of the inlet parcel's
    /// oxygen (see the extent below), booked like an oxidation
    /// parcel — products at each lump's temperature, CO2 debited at
    /// the layer mix temperature, carbon departing at row sensible
    /// enthalpy. The endothermic reaction heat (chem species
    /// enthalpies, lump-weighted) is charged to the layer *gas*
    /// parcel (its temperature falls in the equilibrium solve), not
    /// to the lumps: solution loss in a static bed is paid by the
    /// gas sensible stream that carries the CO2 in, and lumps lose
    /// only the departing carbon's sensible enthalpy (specific
    /// enthalpy, hence temperature, unchanged by the exchange
    /// itself). Zero through-flow (no airflow) or an oxygen-fed
    /// layer books nothing.
    fn boudouard(&mut self, front: &mut Front, li: usize, totals: &mut Totals) {
        if front.through_mol <= 0.0 {
            return;
        }
        let (i_o2, i_n2, i_co, i_co2, _, _, _) = self.indices();
        let gas_total: f64 = front.moles[..self.sys.gases].iter().sum();
        if gas_total <= 0.0 || front.moles[i_co2] <= 0.0 {
            return;
        }
        let m_c = atomic_weight(6) * 1e-3;
        let mut char_kg = 0.0;
        for (k, hl) in self.lumps.iter().enumerate() {
            if self.lump_layer(k) == li {
                char_kg += hl.lump.char_kg();
            }
        }
        if char_kg <= 0.0 {
            return;
        }
        let f = (front.through_mol / gas_total).min(1.0);
        let (b_co, b_co2, b_n2, b_cgr) = self.boud_idx;
        let mut feed = vec![0.0; self.sys_boud.species.len()];
        feed[b_co] = front.moles[i_co] * f;
        feed[b_co2] = front.moles[i_co2] * f;
        feed[b_n2] = front.moles[i_n2] * f;
        feed[b_cgr] = char_kg / m_c;
        let subset_gas = front.moles[i_co] + front.moles[i_co2] + front.moles[i_n2];
        let p_sub = self.cfg.pressure_pa * (subset_gas / gas_total);
        if p_sub <= 0.0 {
            return;
        }
        let fixed = Fixed::Tp {
            t: front.tg_mix,
            p: p_sub,
        };
        let warm = self.warm_boud[li]
            .as_ref()
            .map(|m| (m.as_slice(), front.tg_mix));
        let eq = equilibrate(&self.sys_boud, &feed, fixed, warm)
            .or_else(|_| equilibrate(&self.sys_boud, &feed, fixed, None));
        let Ok(eq) = eq else {
            return;
        };
        self.warm_boud[li] = Some(eq.moles.clone());
        // Surviving extent (mol C): the subset's CO-forming extent
        // beyond the layer's own remaining oxygen (post-booking O2,
        // sub-parcel scale) — the modes share oxygen in the stated
        // priority order (research 2.6): direct char oxidation booked
        // first (lump step), and the oxygen the layer still holds
        // would burn this CO back in the layer parcel, so only the
        // extent past it nets as gasification. (Netting the inlet
        // parcel's oxygen instead was measured and rejected: it
        // strangles the exchange in every layer — below.)
        let xi_eq = ((eq.moles[b_co] - feed[b_co]) * 0.5).clamp(0.0, front.moles[i_co2] * f);
        let o2_sub = front.moles[i_o2] * f;
        let xi = (xi_eq - o2_sub)
            .clamp(0.0, front.moles[i_co2] * f)
            .min(char_kg / m_c);
        if xi <= 0.0 {
            return;
        }
        let (h_co_sp, h_co2_sp, h_cgr_sp) = (
            &self.sys.species[i_co],
            &self.sys.species[i_co2],
            &self.sys.species[self.idx_cgr],
        );
        let mut parcel_h = 0.0;
        let mut departing_total = 0.0;
        let mut dh_total = 0.0;
        let in_layer: Vec<bool> = (0..self.lumps.len())
            .map(|k| self.lump_layer(k) == li)
            .collect();
        for (hl, in_l) in self.lumps.iter_mut().zip(&in_layer) {
            if !in_l {
                continue;
            }
            let share_kg_l = hl.lump.char_kg();
            if share_kg_l <= 0.0 {
                continue;
            }
            let share_mol = xi * share_kg_l / char_kg;
            let t_l = hl.lump.temperature_k();
            let dh = 2.0 * h_co_sp.h(t_l) - h_co2_sp.h(t_l) - h_cgr_sp.h(t_l);
            dh_total += share_mol * dh;
            departing_total += hl.lump.gasify(share_mol * m_c, 0.0);
            parcel_h += 2.0 * share_mol * h_co_sp.h(t_l);
        }
        let debit_h = xi * h_co2_sp.h(front.tg_mix);
        front.moles[i_co2] -= xi;
        front.moles[i_co] += 2.0 * xi;
        totals.gasified_carbon_mol += xi;
        front.h_feed += parcel_h - debit_h - dh_total;
        totals.correction_j += (parcel_h - debit_h - dh_total) - departing_total;
    }

    fn output(&self, totals: &Totals, q_wall: f64, dt: f64) -> HearthOutput {
        let (i_o2, _, i_co, i_co2, _, i_h2, i_ch4) = self.indices();
        let bed: Vec<f64> = self.lumps.iter().map(|h| h.lump.temperature_k()).collect();
        let mean = if bed.is_empty() {
            self.gas.temperature_k
        } else {
            bed.iter().sum::<f64>() / bed.len() as f64
        };
        let unburned = totals.exh[i_co] + totals.exh[i_ch4] + totals.exh[i_h2];
        HearthOutput {
            bed_temperatures_k: bed,
            bed_temperature_k: mean,
            gas_temperature_k: self.gas.temperature_k,
            exhaust_total_mol: totals.exh[..self.sys.gases].iter().sum(),
            exhaust_co2_mol: totals.exh[i_co2],
            exhaust_co_mol: totals.exh[i_co],
            exhaust_carbon_mol: carbon_moles(&self.sys, &totals.exh),
            exhaust_oxygen_mol: oxygen_moles(&self.sys, &totals.exh),
            air_in_mol: totals.air_mol,
            oxidised_carbon_mol: totals.oxidised_carbon_mol,
            gasified_carbon_mol: totals.gasified_carbon_mol,
            steam_mol: totals.steam_mol,
            volatile_mol: totals.volatile_mol,
            volatile_elements_kg: totals.volatile_elements_kg,
            ash_retired_kg: totals.ash_retired_kg,
            volatile_burn_mol_s: totals.volatile_mol / dt,
            smoke_proxy_mol_s: (totals.exh[..self.sys.gases].iter().sum::<f64>() + unburned) / dt,
            radiation_j: totals.radiation_j,
            wall_loss_j: q_wall,
            air_enthalpy_j: totals.air_h,
            exhaust_enthalpy_j: totals.exh_h,
            bath_transfer_j: totals.bath_j,
            transfer_correction_j: totals.correction_j,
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
            volatile_elements_kg: 0.0,
            ash_retired_kg: 0.0,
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
}
