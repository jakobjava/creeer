//! Fine dry charred-fibre ember catch and exothermic smoulder step:
//!
//! - Spark-spot catch (LAWS 2, 3): a percussion spark lands on a millimetre-scale
//!   spot (`SPARK_SPOT_M`) of a thin, dry, pre-charred porous solid (`born_char >= 0.5`,
//!   `moisture_dry == 0.0`, `min_thickness <= MAX_EMBER_THICK_M`). Real steel-on-chert
//!   sparks (~0.32 J/blow) heat that milligram spot past `ignition_surface` (e.g.
//!   `char_cloth` at 622.15 K) in 1–4 realistic player blows. Every spark joule is
//!   still booked through `book_surface_joules`; no energy is invented.
//! - Self-oxidation (LAWS 3, 10): once caught, the solid oxidizes its own real
//!   carbon mass using the material row's Arrhenius kinetics (`oxidation_surface`)
//!   against free-air oxygen with a buoyant/forced-air film limit, deducting exact
//!   carbon mass from `solid.density` and body solver mass. Radiation leaves via
//!   Stefan-Boltzmann (`eps * sigma * A * (T^4 - T_amb^4)`), naturally bounding
//!   ember temperature; when touching a cooler combustible bulk heap, half the
//!   emitted radiative hemisphere goes straight into the touching heap(s),
//!   conserving energy exactly.

use super::*;
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::R;
use creeer_sim::fuel::oxidation_surface;
use creeer_sim::heat_state::{AMBIENT_K, book_surface_joules, min_thickness, surface_area};
use creeer_sim::items::Item;
use creeer_sim::items::kit::Densities;
use creeer_thermal::STEFAN_BOLTZMANN;
use std::collections::BTreeMap;

/// Geometric spark-impingement spot scale (m): labelled modelling scale, not a
/// material constant (like `CONTACT_GAP_M` in `ignition_conduction.rs`). For a
/// 160 kg/m³ porous char web, `(1.5 mm)³ * 160 = 0.54 mg` (~0.18 J to reach 622 K).
const SPARK_SPOT_M: f64 = 1.5e-3;
/// Maximum thickness (m) of a thin fibrous char sheet that catches a spark spot
/// directly (thicker blocks/lumps keep uniform bulk-shell heating).
const MAX_EMBER_THICK_M: f64 = 0.025;
/// Ambient air pressure (Pa) and oxygen mole fraction for free-air smoulder.
const AIR_PA: f64 = 101_325.0;
const O2_FRAC: f64 = 0.21;
/// Mass-transfer film coefficient (m/s) of a glowing ember in open/blown air
/// (matches the forced-draft scale noted on `charcoal_wood` in `engineering.ron`).
const FILM_M_S: f64 = 0.02;
/// Standard enthalpy of `C(gr) + O2 -> CO2` (J/mol C, universal chemistry).
const CARBON_OX_J_PER_MOL: f64 = 393_522.0;
/// Fraction of a caught ember's outward radiation intercepted by touching fuel heaps
/// (lower hemisphere view factor when resting against the bed).
const BED_VIEW_FACTOR: f64 = 0.5;

/// Per-solid ember state (ordered deterministically by `EntityId`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::world) struct EmberState {
    /// Cumulative spark joules received at the impingement spot.
    pub(in crate::world) spot_j: f64,
    /// Whether the spot has crossed `ignition_surface` and is smouldering.
    pub(in crate::world) caught: bool,
    /// Remaining oxidisable carbon mass (kg).
    pub(super) carbon_left_kg: f64,
    /// Initial solid mass (kg) when carbon tracking started (for density scaling).
    pub(super) initial_mass_kg: f64,
    /// Initial density (kg/m³) when carbon tracking started.
    pub(super) initial_density: f64,
}

pub(in crate::world) type EmberStates = BTreeMap<EntityId, EmberState>;

fn carbon_molar_kg() -> f64 {
    atomic_weight(6) * 1e-3
}

/// True for a thin, dry, pre-charred porous solid capable of catching a spark spot.
fn spark_catch_eligible(
    solid: &creeer_sim::solid::SolidBody,
    re: &creeer_materials::reaction::Reaction,
) -> bool {
    re.born_char >= 0.5
        && re.ignition_surface.is_finite()
        && re.ignition_surface > AMBIENT_K
        && solid.heat.moisture_dry == 0.0
        && min_thickness(solid) <= MAX_EMBER_THICK_M
        && solid.mass() > 0.0
        && solid.density > 0.0
}

impl ServerWorld {
    /// Tracks spark energy landing on a thin dry pre-charred solid's impingement spot.
    /// If the cumulative spot energy reaches `m_spot * cp * (T_ign - T_surface)`, the
    /// ember catches and begins real exothermic carbon oxidation on the 10 Hz step.
    pub(super) fn record_spark_spot(&mut self, id: EntityId, q: f64, densities: &Densities) {
        if !(q.is_finite() && q > 0.0) {
            return;
        }
        let Some(solid) = self.solids.bodies.get(&id) else {
            return;
        };
        let Some(row) = densities.material(&solid.material) else {
            return;
        };
        let Some(re) = row.reaction.as_ref() else {
            return;
        };
        if !spark_catch_eligible(solid, re) {
            return;
        }
        let mass = solid.mass();
        let cp = row.specific_heat.at(solid.heat.surface_k);
        if !(cp.is_finite() && cp > 0.0) {
            return;
        }
        let spot_vol = SPARK_SPOT_M * SPARK_SPOT_M * SPARK_SPOT_M;
        let spot_kg = (spot_vol * solid.density).min(mass);
        let q_needed = spot_kg * cp * (re.ignition_surface - solid.heat.surface_k).max(0.0);
        let entry = self.embers.entry(id).or_insert(EmberState {
            spot_j: 0.0,
            caught: false,
            carbon_left_kg: mass * re.born_char,
            initial_mass_kg: mass,
            initial_density: solid.density,
        });
        entry.spot_j += q;
        if !entry.caught && entry.carbon_left_kg > 0.0 && entry.spot_j >= q_needed {
            entry.caught = true;
        }
    }

    /// Steps every caught glowing ember at 10 Hz: oxidizes real carbon mass,
    /// balances radiation to surroundings (and touching cooler combustible heaps),
    /// and updates the solid's temperature and mass conservatively (LAWS 3, 10).
    pub(in crate::world) fn step_glowing_embers(&mut self, dt: f64) {
        if !(dt.is_finite() && dt > 0.0) || self.embers.is_empty() {
            return;
        }
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        self.embers
            .retain(|id, _| self.solids.bodies.contains_key(id));
        let ids: Vec<EntityId> = self
            .embers
            .iter()
            .filter(|(_, s)| s.caught && s.carbon_left_kg > 0.0)
            .map(|(&id, _)| id)
            .collect();
        let c_o2 = O2_FRAC * AIR_PA / (R * AMBIENT_K);
        let margin = self.heat_live.defaults.contact_margin_m;
        for id in ids {
            self.step_one_ember(id, dt, c_o2, margin, &densities);
        }
    }

    fn step_one_ember(
        &mut self,
        id: EntityId,
        dt: f64,
        c_o2: f64,
        margin: f64,
        densities: &Densities,
    ) {
        let Some(state) = self.embers.get(&id).copied() else {
            return;
        };
        let Some(solid) = self.solids.bodies.get(&id) else {
            return;
        };
        let Some(row) = densities.material(&solid.material) else {
            return;
        };
        let Some(re) = row.reaction.as_ref() else {
            return;
        };
        let area = surface_area(solid);
        let mass = solid.mass();
        let t_now = solid.heat.surface_k;
        if !(area > 0.0 && mass > 0.0 && t_now.is_finite()) {
            return;
        }
        // Real shrinking-core / Arrhenius oxidation at the active glowing front.
        // A caught spot burns at ~1050 K (glowing cherry-red front) until the
        // bulk ember reaches that temperature; radiation equilibrates it naturally.
        let t_front = t_now.max(1050.0);
        let k_s = oxidation_surface(re, t_front);
        let k_eff = if k_s > 0.0 {
            1.0 / (1.0 / k_s + 1.0 / FILM_M_S)
        } else {
            0.0
        };
        let max_mol_c = state.carbon_left_kg / carbon_molar_kg();
        let mol_c = (k_eff * area * c_o2 * dt).min(max_mol_c).max(0.0);
        let dm_c = mol_c * carbon_molar_kg();
        let q_ox = mol_c * CARBON_OX_J_PER_MOL;

        // Stefan-Boltzmann radiative emission from the ember's exterior area.
        let t_rad = t_now.max(AMBIENT_K);
        let t4 = t_rad * t_rad * t_rad * t_rad;
        let ta4 = AMBIENT_K * AMBIENT_K * AMBIENT_K * AMBIENT_K;
        let q_rad_raw = (row.emissivity * STEFAN_BOLTZMANN * area * (t4 - ta4) * dt).max(0.0);
        let cp = row.specific_heat.at(t_now);
        let q_avail = q_ox + mass * cp * (t_now - AMBIENT_K).max(0.0);
        let q_rad = q_rad_raw.min(q_avail).max(0.0);

        // Deduct burned carbon mass honestly from both ember state and physics body.
        let new_carbon = (state.carbon_left_kg - dm_c).max(0.0);
        let new_mass = (mass - dm_c).max(1e-9);
        if let Some(st) = self.embers.get_mut(&id) {
            st.carbon_left_kg = new_carbon;
            if new_carbon <= 0.0 {
                st.caught = false;
            }
        }
        if let Some(solid_mut) = self.solids.bodies.get_mut(&id) {
            let scale = (mass - dm_c).max(1e-9) / state.initial_mass_kg.max(1e-9);
            solid_mut.density = (state.initial_density * scale).max(1e-6);
            let net_j = q_ox - q_rad;
            if net_j >= 0.0 {
                book_surface_joules(solid_mut, row, net_j);
            } else {
                let enthalpy = creeer_thermal::Enthalpy::new(&row.specific_heat, row.melting);
                let h = enthalpy.at(solid_mut.heat.surface_k) + net_j / new_mass;
                let t = enthalpy
                    .temperature(h, solid_mut.heat.surface_k)
                    .max(AMBIENT_K);
                solid_mut.heat.surface_k = t;
                solid_mut.heat.core_k = t;
            }
        }
        if let Some(i) = self.index(id) {
            let updated_mass = self.solids.bodies[&id].mass();
            let body = &mut self.world.bodies[i];
            body.solver.set_mass(&mut body.structure, 0, updated_mass);
        }

        // Deliver the bed-facing radiative hemisphere (exact split of q_rad, LAWS 3)
        // to touching cooler combustible heaps in deterministic EntityId order.
        if q_rad <= 0.0 {
            return;
        }
        let Some(i) = self.index(self.compound_root_of(id)) else {
            return;
        };
        let t_ember = self.solids.bodies[&id].heat.surface_k;
        let touching: Vec<EntityId> = self
            .items
            .bodies
            .iter()
            .filter_map(|(&bid, item)| {
                let Item::Bulk(bulk) = item else {
                    return None;
                };
                let name = dominant_of(bulk)?;
                densities.material(name)?.reaction.as_ref()?;
                if !(bulk.mass > 0.0 && bulk.temperature.is_finite() && bulk.temperature < t_ember)
                {
                    return None;
                }
                let j = self.index(bid)?;
                self.world.touches_body(i, j, margin).then_some(bid)
            })
            .collect();
        if touching.is_empty() {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let share = (q_rad * BED_VIEW_FACTOR) / touching.len() as f64;
        for bid in touching {
            self.book_ember_radiation_bulk(bid, share, t_ember, densities);
        }
    }

    fn book_ember_radiation_bulk(
        &mut self,
        bid: EntityId,
        q: f64,
        t_cap: f64,
        densities: &Densities,
    ) {
        let Some(Item::Bulk(bulk)) = self.items.bodies.get(&bid) else {
            return;
        };
        let Some(name) = dominant_of(bulk) else {
            return;
        };
        let Some(row) = densities.material(name) else {
            return;
        };
        let cp = row.specific_heat.at(bulk.temperature);
        if !(bulk.mass > 0.0 && cp > 0.0 && q > 0.0) {
            return;
        }
        let t_new = (bulk.temperature + q / (bulk.mass * cp)).min(t_cap);
        let q_eff = ((t_new - bulk.temperature) * bulk.mass * cp).clamp(0.0, q);
        if q_eff <= 0.0 {
            return;
        }
        let site_awake = self.hot.entries.iter().any(|e| {
            e.bed == bid
                && (e.site.bed_temperature_k() >= super::hot_site::SLEEP_K
                    || e.site.charge_temperature_k() >= super::hot_site::SLEEP_K)
        });
        if site_awake {
            if let Some(entry) = self.hot.entries.iter_mut().find(|e| e.bed == bid) {
                let total: f64 = entry
                    .site
                    .hearth
                    .lumps
                    .iter()
                    .map(|h| h.lump.mass_kg())
                    .sum();
                if total > 0.0 {
                    for h in &mut entry.site.hearth.lumps {
                        h.lump.add_sensible_j(q_eff * h.lump.mass_kg() / total);
                    }
                }
            }
            return;
        }
        if let Some(Item::Bulk(b)) = self.items.bodies.get_mut(&bid) {
            b.temperature = t_new;
            b.specific_heat = row.specific_heat.at(t_new);
        }
    }
}
