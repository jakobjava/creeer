//! Percussion spark deposit (brief requirement 2, forge part 2): a strike
//! whose head/target pair carries a spark yield (data/friction.ron) turns
//! that fraction of the strike's mechanical energy into spark heat on
//! nearby combustible receivers -- solids' surface shells through the
//! existing `book_surface_joules`, fuel bulk heaps through their sensible
//! heat -- before any cut sizing refuses the blow, so a strike that cuts
//! nothing still sparks. Energy-conserved by construction: the receivers
//! share the budget in EntityId order, each capped by what remains, so the
//! booked sum never exceeds the spark budget (LAWS 3), and iteration is
//! ordered with no randomness (LAWS 10).
//!
//! The hot-site system reads matter (`hot_site_discover.rs`): a bulk
//! heated past [`super::hot_site::SLEEP_K`] wakes its site the existing
//! generic way -- discovery rebuilds from the hot matter and the site steps
//! -- and a bed whose site is already stepping is fed through the site's
//! own bed lumps by mass share (the parcel's write-back owns the bulk's
//! temperature while it steps), never a new burning system.

use super::*;
use creeer_sim::heat_state::book_surface_joules;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::{Bulk, Item};

/// Spark reach (m): receivers this far of the struck hit point receive sparks.
const SPARK_REACH_M: f64 = 0.25;

impl ServerWorld {
    /// Deposits the percussion sparks of one real contact strike of
    /// `head_mat` on `target_mat` delivering `energy_j` J at world point
    /// `hit_world`: the pair's spark yield of the energy, spread over the
    /// nearby combustible receivers in EntityId order, capped by the budget.
    pub(super) fn deposit_strike_sparks(
        &mut self,
        head_mat: &str,
        target_mat: &str,
        energy_j: f64,
        hit_world: DVec3,
    ) {
        let Some(owned) = self.items.densities.clone() else {
            return;
        };
        let densities = &owned;
        let yield_ = densities.spark_yield(head_mat, target_mat);
        if !(yield_.is_finite() && yield_ > 0.0) || !(energy_j.is_finite() && energy_j > 0.0) {
            return;
        }
        if !hit_world.is_finite() {
            return;
        }
        let spark_j = energy_j * yield_;
        // Receivers within reach, found in registry order then sorted by id:
        // the same matter yields the same ordered list every strike.
        let mut receivers: Vec<EntityId> = Vec::new();
        for (id, solid) in &self.solids.bodies {
            let Some(row) = densities.material(&solid.material) else {
                continue;
            };
            let Some(reaction) = row.reaction.as_ref() else {
                continue;
            };
            if reaction.ignition_surface <= 0.0 {
                continue;
            }
            let Some((centre, _)) = self.pose(*id) else {
                continue;
            };
            if (centre - hit_world).length() > SPARK_REACH_M {
                continue;
            }
            receivers.push(*id);
        }
        for (id, item) in &self.items.bodies {
            let Item::Bulk(bulk) = item else {
                continue;
            };
            let Some(name) = dominant_of(bulk) else {
                continue;
            };
            let Some(row) = densities.material(name) else {
                continue;
            };
            if row.reaction.is_none() {
                continue;
            }
            let Some((centre, _)) = self.pose(*id) else {
                continue;
            };
            if (centre - hit_world).length() > SPARK_REACH_M {
                continue;
            }
            receivers.push(*id);
        }
        receivers.sort();
        receivers.dedup();
        let count = receivers.len();
        if count == 0 {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let share = spark_j / count as f64;
        let mut remaining = spark_j;
        for &id in &receivers {
            let q = share.min(remaining);
            remaining -= q;
            if q <= 0.0 {
                continue;
            }
            if self.solids.bodies.contains_key(&id) {
                self.book_spark_solid(id, q, densities);
            } else {
                self.book_spark_bulk(id, q, densities);
            }
        }
    }

    /// Books `q` J of spark heat into solid `id`'s surface shell.
    fn book_spark_solid(&mut self, id: EntityId, q: f64, densities: &Densities) {
        let Some(solid) = self.solids.bodies.get_mut(&id) else {
            return;
        };
        let Some(material) = densities.material(&solid.material) else {
            return;
        };
        book_surface_joules(solid, material, q);
    }

    /// Adds `q` J of spark heat to bulk heap `id`'s temperature
    /// (dT = q / (mass x c_p) with the material's real specific heat),
    /// feeding a live hot site whose bed this heap is when it passes
    /// [`super::hot_site::SLEEP_K`] the existing generic way.
    fn book_spark_bulk(&mut self, id: EntityId, q: f64, densities: &Densities) {
        let Some(Item::Bulk(bulk)) = self.items.bodies.get(&id) else {
            return;
        };
        let Some(name) = dominant_of(bulk) else {
            return;
        };
        let Some(row) = densities.material(name) else {
            return;
        };
        if row.reaction.is_none() {
            return;
        }
        let mass = bulk.mass;
        let cp = row.specific_heat.at(bulk.temperature);
        if !(mass.is_finite() && mass > 0.0 && cp.is_finite() && cp > 0.0) {
            return;
        }
        let temperature = bulk.temperature + q / (mass * cp);
        if !temperature.is_finite() {
            return;
        }
        // A live site whose bed this heap is owns the bulk's temperature
        // through its write-back while it steps: feed its bed lumps by mass
        // share (hot_site.rs refund_bed's settle) instead of the bulk alone,
        // so the spark heat reaches the parcel exactly once.
        let site_awake = self.hot.entries.iter().any(|e| {
            e.bed == id
                && (e.site.bed_temperature_k() >= super::hot_site::SLEEP_K
                    || e.site.charge_temperature_k() >= super::hot_site::SLEEP_K)
        });
        if site_awake {
            if let Some(entry) = self.hot.entries.iter_mut().find(|e| e.bed == id) {
                let total: f64 = entry
                    .site
                    .hearth
                    .lumps
                    .iter()
                    .map(|h| h.lump.mass_kg())
                    .sum();
                if total > 0.0 {
                    for h in &mut entry.site.hearth.lumps {
                        h.lump.add_sensible_j(q * h.lump.mass_kg() / total);
                    }
                }
            }
            return;
        }
        let Some(Item::Bulk(bulk)) = self.items.bodies.get_mut(&id) else {
            return;
        };
        bulk.temperature = temperature;
        bulk.specific_heat = row.specific_heat.at(temperature);
    }

    /// Ember-to-bulk conduction at 10 Hz (brief requirement 3): a solid whose
    /// surface is at or above its material's ignition surface (a glowing ember)
    /// conducts into every cooler combustible bulk heap it touches,
    /// Q = G * (T_hot - T_cold) * dt, clamped so a heap never passes the ember
    /// and conserving energy exactly: the ember's surface shell loses the
    /// joules the heap gains (LAWS 3), deterministically, no randomness.
    pub(super) fn transfer_contact_ignition(&mut self, dt: f64) {
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        if !(dt.is_finite() && dt > 0.0) {
            return;
        }
        let margin = self.heat_live.defaults.contact_margin_m;
        let hot: Vec<EntityId> = self
            .solids
            .bodies
            .iter()
            .filter(|(_, s)| {
                let Some(row) = densities.material(&s.material) else {
                    return false;
                };
                let Some(re) = row.reaction.as_ref() else {
                    return false;
                };
                re.ignition_surface.is_finite() && s.heat.surface_k >= re.ignition_surface
            })
            .map(|(id, _)| *id)
            .collect();
        for id in hot {
            self.ember_conduction_pass(id, dt, &densities, margin);
        }
    }

    /// One glowing solid's conduction pass over the cooler combustible heaps
    /// touching it, in entity order (see [`transfer_contact_ignition`]).
    fn ember_conduction_pass(&mut self, id: EntityId, dt: f64, densities: &Densities, margin: f64) {
        let root = self.compound_root_of(id);
        let Some(i) = self.index(root) else {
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
        let t_hot = solid.heat.surface_k;
        if !(re.ignition_surface.is_finite() && t_hot >= re.ignition_surface) {
            return;
        }
        let cp_hot = row.specific_heat.at(t_hot);
        let k_hot = row.conductivity.at(t_hot);
        let mass = solid.mass();
        let two =
            creeer_sim::heat_state::min_thickness(solid) > creeer_sim::heat_state::TWO_NODE_OVER_M;
        let shell_kg = if two { 0.25 * mass } else { mass };
        let area_m2 = creeer_sim::heat_state::surface_area(solid);
        let enthalpy = creeer_thermal::Enthalpy::new(&row.specific_heat, row.melting);
        if !(mass.is_finite()
            && mass > 0.0
            && k_hot.is_finite()
            && k_hot > 0.0
            && cp_hot.is_finite()
            && cp_hot > 0.0
            && area_m2.is_finite()
            && area_m2 > 0.0)
        {
            return;
        }
        let mut plan: Vec<(EntityId, f64)> = Vec::new();
        for (bid, item) in &self.items.bodies {
            let Item::Bulk(bulk) = item else {
                continue;
            };
            if !(bulk.mass.is_finite() && bulk.mass > 0.0) {
                continue;
            }
            let Some(name) = dominant_of(bulk) else {
                continue;
            };
            let Some(brow) = densities.material(name) else {
                continue;
            };
            if brow.reaction.is_none() {
                continue;
            }
            let t_cold = bulk.temperature;
            if !(t_cold.is_finite() && t_cold < t_hot) {
                continue;
            }
            let Some(j) = self.index(*bid) else {
                continue;
            };
            if !self.world.touches_body(i, j, margin) {
                continue;
            }
            let d_t = t_hot - t_cold;
            let vol = bulk.volume();
            if !(vol.is_finite() && vol > 0.0) {
                continue;
            }
            // Contact conductance G = k * A / L (W/K): the ember's conductivity
            // at its surface temperature, a patch at the heap's volume scale
            // capped by the ember's own exterior area, over a labelled modelling
            // contact gap (ADR addendum, ember-to-bulk conduction).
            let scale = creeer_math::det::cbrt(vol);
            let patch = (scale * scale).min(area_m2);
            let g_w_per_k = k_hot * patch / CONTACT_GAP_M;
            let q = g_w_per_k * d_t * dt;
            let cp_cold = brow.specific_heat.at(t_cold);
            if !(q.is_finite() && q > 0.0 && cp_cold.is_finite() && cp_cold > 0.0) {
                continue;
            }
            // Clamps: the heap never passes the ember (its own heat capacity
            // share of the gap), and the ember's surface shell never gives
            // more than its share of the gap holds in enthalpy.
            let q_cap_equal = d_t * bulk.mass * cp_cold;
            let avail = shell_kg * (enthalpy.at(t_hot) - enthalpy.at(t_cold));
            let q_cap_hot = if avail.is_finite() && avail > 0.0 {
                avail
            } else {
                d_t * shell_kg * cp_hot
            };
            let q = q.min(q_cap_equal).min(q_cap_hot);
            if q <= 0.0 {
                continue;
            }
            plan.push((*bid, q));
        }
        for (bid, q) in plan {
            self.ember_deliver(id, bid, q, t_hot, densities);
        }
    }

    /// Delivers one capped conduction `q` J from glowing solid `id` into heap
    /// `bid`: exact joules move (the ember's surface shell loses what the heap
    /// gains), clamped so the heap never passes the ember.
    fn ember_deliver(
        &mut self,
        id: EntityId,
        bid: EntityId,
        q: f64,
        t_hot: f64,
        densities: &Densities,
    ) {
        let Some(bulk) = self.items.bodies.get(&bid).and_then(|i| match i {
            Item::Bulk(b) => Some(b.clone()),
            _ => None,
        }) else {
            return;
        };
        let Some(name) = dominant_of(&bulk) else {
            return;
        };
        let Some(row) = densities.material(name) else {
            return;
        };
        if row.reaction.is_none() {
            return;
        }
        let t_cold = bulk.temperature;
        let cp_cold = row.specific_heat.at(t_cold);
        if !(t_cold.is_finite() && cp_cold.is_finite() && cp_cold > 0.0 && bulk.mass > 0.0) {
            return;
        }
        let t_new_raw = t_cold + q / (bulk.mass * cp_cold);
        if !t_new_raw.is_finite() {
            return;
        }
        let t_new = t_new_raw.min(t_hot);
        if t_new <= t_cold {
            return;
        }
        let q_eff = (t_new - t_cold) * bulk.mass * cp_cold;
        let q_eff = q_eff.min(q).max(0.0);
        if q_eff <= 0.0 {
            return;
        }
        // A live site whose bed this heap is owns its temperature through its
        // write-back while it steps: feed its bed lumps by mass share instead
        // of the bulk alone, exactly once (as the spark deposit does).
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
        } else if let Some(Item::Bulk(bulk_mut)) = self.items.bodies.get_mut(&bid) {
            bulk_mut.temperature = t_new;
            bulk_mut.specific_heat = row.specific_heat.at(t_new);
        }
        // The ember's surface shell loses exactly what the heap (or its site's
        // lumps) gained.
        let Some(solid) = self.solids.bodies.get_mut(&id) else {
            return;
        };
        let Some(hot_row) = densities.material(&solid.material) else {
            return;
        };
        take_surface_joules(solid, hot_row, q_eff);
    }
}

/// The dominant constituent of a bulk heap by mass share (its material).
fn dominant_of(bulk: &Bulk) -> Option<&str> {
    bulk.composition
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, _)| name.as_str())
}

/// Modelling contact gap (m) of the ember-to-bulk conduction link: the labelled
/// L of G = k*A/L, not a material constant (ADR addendum, ember-to-bulk).
const CONTACT_GAP_M: f64 = 0.01;

/// Takes `joules` J out of the surface shell of `solid` (of `material`), the
/// mirror of [`book_surface_joules`]: the same enthalpy inversion, sign flipped,
/// so a transfer's joules leave exactly what the receiver gained (LAWS 3).
fn take_surface_joules(
    solid: &mut creeer_sim::solid::SolidBody,
    material: &creeer_materials::Material,
    joules: f64,
) {
    if joules <= 0.0 {
        return;
    }
    let mass = solid.mass();
    let two =
        creeer_sim::heat_state::min_thickness(solid) > creeer_sim::heat_state::TWO_NODE_OVER_M;
    let enthalpy = creeer_thermal::Enthalpy::new(&material.specific_heat, material.melting);
    let heat: &mut creeer_sim::heat_state::SolidHeat = &mut solid.heat;
    if two {
        let shell = 0.25 * mass;
        let h = enthalpy.at(heat.surface_k) - joules / shell;
        heat.surface_k = enthalpy.temperature(h, heat.surface_k);
    } else {
        let total = creeer_sim::heat_state::enthalpy_joules(material, mass, heat) - joules;
        let t = enthalpy.temperature(total / mass, heat.surface_k);
        heat.surface_k = t;
        heat.core_k = t;
    }
}

#[cfg(test)]
#[path = "ignition_tests.rs"]
mod ignition_tests;
#[cfg(test)]
#[path = "ignition_tests2.rs"]
mod ignition_tests2;
