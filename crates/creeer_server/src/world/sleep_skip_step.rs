//! Stability-bounded thermal stepping and matter write-back for `sleep_skip`
//! (split from `sleep_skip.rs` for the 400-line limit; ADR-0123).

use super::hot_site::{HOT_DT_S, SLEEP_K};
use super::*;
use creeer_materials::MaterialTable;
use creeer_materials::species::R;
use creeer_math::det;
use creeer_net::entity::EntityId;
use creeer_sim::enclosure::Enclosure;
use creeer_sim::hearth::{Hearth, series_port_flow_m3_s};
use creeer_sim::items::{Bulk, Item};
use creeer_thermal::STEFAN_BOLTZMANN;

/// Smallest adaptive step while any site is hot (s): matches the 10 Hz tick.
const SLEEP_MIN_DT_S: f64 = HOT_DT_S;
/// Largest adaptive step while any site is hot (s).
const SLEEP_HOT_MAX_DT_S: f64 = 10.0;
/// Largest step while molten mould pools are freezing (s).
const SLEEP_CAST_MAX_DT_S: f64 = 1.0;
/// Leap step when every thermal site, enclosure, and pool is cold/asleep (s).
const SLEEP_COLD_DT_S: f64 = 60.0;
/// Safety factor on explicit physical time constants (`dt <= c * tau`).
const STABILITY_COURANT: f64 = 0.5;
/// Tighter safety factor for T^4 radiative cooling/exchange steps.
const RADIATION_COURANT: f64 = 0.1;

fn first_bulk_mut(items: &mut [Item]) -> Option<&mut Bulk> {
    items.iter_mut().find_map(|i| match i {
        Item::Bulk(b) if b.mass > 0.0 => Some(b),
        _ => None,
    })
}

/// Explicit stability bound (s) for one `Hearth` under inflow `q_m3_s`.
/// Bounds gas volume turnover (`tau_flush`), gas wall loss (`tau_wall`), and
/// fuel-lump Stefan-Boltzmann cooling (`tau_rad_bed`).
fn hearth_safe_dt(hearth: &Hearth, q_m3_s: f64) -> f64 {
    let mut lim = SLEEP_HOT_MAX_DT_S;
    let sys = &hearth.sys;
    let cfg = hearth.cfg;
    let n_layers = hearth.layers.len().max(1);
    #[allow(clippy::cast_precision_loss)]
    let wall_per_layer = cfg.wall_conductance_w_per_k / n_layers as f64;
    let n_air_per_s = if q_m3_s > 0.0 {
        cfg.pressure_pa * q_m3_s / (R * cfg.ambient_k)
    } else {
        0.0
    };
    for layer in &hearth.layers {
        let n_gas = layer.gas_moles(sys);
        if n_air_per_s > 0.0 && n_gas > 0.0 {
            lim = lim.min(STABILITY_COURANT * (n_gas / n_air_per_s));
        }
        if wall_per_layer > 0.0 {
            let c_gas = sys.heat_capacity(&layer.moles, layer.temperature_k);
            if c_gas > 0.0 {
                lim = lim.min(STABILITY_COURANT * (c_gas / wall_per_layer));
            }
        }
    }
    for hl in &hearth.lumps {
        let t = hl.lump.temperature_k();
        let excess = t - cfg.ambient_k;
        if excess <= 1.0 || hl.radiation_area_m2 <= 0.0 || hearth.emissivity <= 0.0 {
            continue;
        }
        let c_lump = (hl.lump.sensible_joules() / excess).abs();
        let g_rad =
            4.0 * hearth.emissivity * STEFAN_BOLTZMANN * hl.radiation_area_m2 * det::pow(t, 3.0);
        if c_lump > 0.0 && g_rad > 0.0 {
            lim = lim.min(RADIATION_COURANT * (c_lump / g_rad));
        }
    }
    lim
}

/// Radiative exchange stability bound (s) for a hot-site charge pool.
fn charge_rad_safe_dt(charge: &Bulk, bed_k: f64, exchange_area_m2: f64, emissivity: f64) -> f64 {
    let c_charge = charge.mass * charge.specific_heat;
    let t_max = bed_k.max(charge.temperature);
    if c_charge <= 0.0 || exchange_area_m2 <= 0.0 || emissivity <= 0.0 || t_max <= 0.0 {
        return SLEEP_HOT_MAX_DT_S;
    }
    let g_rad = 4.0 * emissivity * STEFAN_BOLTZMANN * exchange_area_m2 * det::pow(t_max, 3.0);
    if g_rad > 0.0 {
        RADIATION_COURANT * (c_charge / g_rad)
    } else {
        SLEEP_HOT_MAX_DT_S
    }
}

/// Approximate buoyancy-driven port flow (m3/s) for an enclosure stability check.
fn enclosure_port_flow(enc: &Enclosure) -> f64 {
    let ports = enc.ports();
    if ports.inlet.area_m2 <= 0.0 || ports.outlet.area_m2 <= 0.0 || ports.draft_pressure_pa <= 0.0 {
        return 0.0;
    }
    let h = enc.hearth();
    let cfg = h.cfg;
    let sys = &h.sys;
    let (Some(i_o2), Some(i_n2)) = (sys.index("O2"), sys.index("N2")) else {
        return 0.0;
    };
    let m_air = cfg.oxygen_mole_fraction * sys.species[i_o2].molar_mass
        + (1.0 - cfg.oxygen_mole_fraction) * sys.species[i_n2].molar_mass;
    let rho_in = cfg.pressure_pa * m_air / (R * cfg.ambient_k);
    let rho_out = h.layers.last().map_or(rho_in, |last| {
        let total: f64 = last.moles[..sys.gases].iter().sum();
        if total > 0.0 {
            let mass: f64 = last.moles[..sys.gases]
                .iter()
                .zip(&sys.species[..sys.gases])
                .map(|(n, s)| n * s.molar_mass)
                .sum();
            cfg.pressure_pa * (mass / total) / (R * last.temperature_k)
        } else {
            rho_in
        }
    });
    series_port_flow_m3_s(
        &ports.inlet,
        &ports.outlet,
        ports.draft_pressure_pa,
        rho_in,
        rho_out,
    )
}

impl ServerWorld {
    /// Whether any hollow piece outside hot sites holds a partly molten bulk.
    pub(super) fn has_active_mould_pool(&self) -> bool {
        self.items.bodies.iter().any(|(id, item)| {
            !self.hot_site_member(*id)
                && matches!(item, Item::Piece(p, inside) if p.inside().is_some()
                    && inside.iter().any(|x| matches!(x, Item::Bulk(b) if b.mass > 0.0 && b.phase_fraction_solid < 1.0)))
        })
    }

    /// Which hot-site entries are currently joined to a chamber nozzle.
    pub(super) fn joined_hot_flags(&self) -> Vec<bool> {
        let nozzles: Vec<EntityId> = self
            .chambers
            .iter()
            .filter_map(|a| a.nozzle)
            .chain(self.heat_live.shaft_nozzle.values().copied())
            .collect();
        self.hot
            .entries
            .iter()
            .map(|e| nozzles.iter().any(|nz| self.bodies_contact(*nz, e.bed)))
            .collect()
    }

    /// Consumes any partial banked credits once before entering the sleep loop.
    pub(super) fn consume_sleep_credits(&mut self, joined_hot: &[bool], table: &MaterialTable) {
        for (idx, e) in self.hot.entries.iter_mut().enumerate() {
            if e.parked_credit_s > 0.0 {
                let credit = e.parked_credit_s;
                e.parked_credit_s = 0.0;
                let default_flow = e.site.airflow_m3_s();
                if joined_hot.get(idx).copied().unwrap_or(false) {
                    e.site.set_airflow_m3_s(0.0);
                }
                let _ = e.site.step(credit, table);
                e.site.set_airflow_m3_s(default_flow);
            }
        }
        if self.heat_live.enclosure_credit_s > 0.0 {
            let credit = self.heat_live.enclosure_credit_s;
            self.heat_live.enclosure_credit_s = 0.0;
            for cluster in &mut self.heat_live.clusters {
                if !cluster.registry.is_empty() {
                    let _ = cluster.registry.step(credit);
                }
            }
        }
    }

    /// Computes the next safe coarse step size (s) from active physical sites.
    pub(super) fn sleep_safe_dt(
        &self,
        joined_hot: &[bool],
        remaining_s: f64,
        has_pools: bool,
    ) -> f64 {
        let mut any_hot = false;
        let mut lim = SLEEP_HOT_MAX_DT_S;
        for (idx, e) in self.hot.entries.iter().enumerate() {
            if e.site.bed_temperature_k() < SLEEP_K && e.site.charge_temperature_k() < SLEEP_K {
                continue;
            }
            any_hot = true;
            let q = if joined_hot.get(idx).copied().unwrap_or(false) {
                0.0
            } else {
                e.site.airflow_m3_s()
            };
            lim = lim.min(hearth_safe_dt(&e.site.hearth, q));
            let (_, area, eps) = e.site.site_fields();
            lim = lim.min(charge_rad_safe_dt(
                e.site.charge_bulk(),
                e.site.bed_temperature_k(),
                area,
                eps,
            ));
        }
        for e in &self.hot.shaft_entries {
            if e.site.bed_temperature_k() < SLEEP_K {
                continue;
            }
            any_hot = true;
            lim = lim.min(hearth_safe_dt(&e.site.hearth, e.site.airflow_m3_s));
        }
        for cluster in &self.heat_live.clusters {
            for enc in cluster.registry.enclosures() {
                if enc.sleeping() {
                    continue;
                }
                any_hot = true;
                lim = lim.min(hearth_safe_dt(enc.hearth(), enclosure_port_flow(enc)));
            }
        }
        let dt = if has_pools {
            lim.min(SLEEP_CAST_MAX_DT_S)
                .clamp(SLEEP_MIN_DT_S, SLEEP_CAST_MAX_DT_S)
        } else if any_hot {
            lim.clamp(SLEEP_MIN_DT_S, SLEEP_HOT_MAX_DT_S)
        } else {
            SLEEP_COLD_DT_S
        };
        dt.min(remaining_s)
    }

    /// Advances every thermal subsystem by one coarse step `dt`.
    pub(super) fn step_sleep_thermal(
        &mut self,
        dt: f64,
        joined_hot: &[bool],
        has_pools: bool,
        table: &MaterialTable,
    ) -> Result<(), String> {
        for (idx, e) in self.hot.entries.iter_mut().enumerate() {
            let default_flow = e.site.airflow_m3_s();
            if joined_hot.get(idx).copied().unwrap_or(false) {
                e.site.set_airflow_m3_s(0.0);
            }
            let out = e.site.step(dt, table);
            e.site.set_airflow_m3_s(default_flow);
            if !(out.bed_temperature_k.is_finite()
                && out.gas_temperature_k.is_finite()
                && out.charge_temperature_k.is_finite())
            {
                return Err("non-finite temperature during sleep step".into());
            }
        }
        for e in &mut self.hot.shaft_entries {
            let out = e.site.step(dt, table);
            if !out.bed_temperature_k.is_finite() {
                return Err("non-finite shaft temperature during sleep step".into());
            }
        }
        for cluster in &mut self.heat_live.clusters {
            if !cluster.registry.is_empty() {
                let _ = cluster.registry.step(dt);
            }
        }
        if has_pools {
            self.hot_casts_step(dt);
        }
        self.conduct_inward(dt);
        Ok(())
    }

    /// Writes stepped hot-site, shaft-site, and enclosure states back to matter.
    pub(super) fn flush_sleep_thermal_to_matter(&mut self) {
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        for e in &self.hot.entries {
            let charge = e.site.charge_bulk().clone();
            if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&e.crucible)
                && let Some(b) = first_bulk_mut(inside)
            {
                *b = charge;
            }
            if let Some(i) = self.index(e.crucible) {
                let mass = self.items.bodies[&e.crucible].mass();
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
            }
            let (bed_mass, bed_temp) = (e.site.bed_mass_kg(), e.site.bed_temperature_k());
            if let Some(Item::Bulk(b)) = self.items.bodies.get_mut(&e.bed)
                && let Some(row) = densities.material(&e.bed_row)
            {
                b.mass = bed_mass;
                b.temperature = bed_temp;
                b.specific_heat = row.specific_heat.at(bed_temp);
            }
            if let Some(i) = self.index(e.bed) {
                let mass = self.items.bodies[&e.bed].mass();
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
            }
        }
        let shafts_done: Vec<(EntityId, EntityId, String, Vec<Bulk>, f64, f64)> = self
            .hot
            .shaft_entries
            .iter_mut()
            .map(|e| {
                let inside = e.site.written_bulks();
                e.snapshot = inside.clone();
                (
                    e.piece,
                    e.bed,
                    e.bed_row.clone(),
                    inside,
                    e.site.bed_mass_kg(),
                    e.site.bed_temperature_k(),
                )
            })
            .collect();
        for (piece, bed, bed_row, inside, bed_mass, bed_temp) in shafts_done {
            if let Some(Item::Piece(_, cur)) = self.items.bodies.get_mut(&piece) {
                *cur = inside.into_iter().map(Item::Bulk).collect();
            }
            if let Some(i) = self.index(piece) {
                let mass = self.items.bodies[&piece].mass();
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
            }
            if let Some(Item::Bulk(b)) = self.items.bodies.get_mut(&bed)
                && let Some(row) = densities.material(&bed_row)
            {
                b.mass = bed_mass;
                b.temperature = bed_temp;
                b.specific_heat = row.specific_heat.at(bed_temp);
            }
            if let Some(i) = self.index(bed) {
                let mass = self.items.bodies[&bed].mass();
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
            }
        }
        let syncs = self.enclosure_synced_states();
        for (entity, heat) in syncs {
            if let Some(solid) = self.solids.bodies.get_mut(&entity) {
                solid.heat = heat;
            }
        }
    }
}
