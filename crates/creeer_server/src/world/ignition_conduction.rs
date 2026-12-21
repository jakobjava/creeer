//! Ember-to-bulk conduction helpers (brief requirement 3): the per-solid pass
//! and delivery split from `ignition.rs` for the 400-line limit; the entry
//! [`transfer_contact_ignition`](super::ignition::transfer_contact_ignition)
//! lives there and calls these.

use super::*;

impl ServerWorld {
    /// One glowing solid's conduction pass over the cooler combustible heaps
    /// touching it, in entity order (see [`transfer_contact_ignition`]).
    pub(super) fn ember_conduction_pass(
        &mut self,
        id: EntityId,
        dt: f64,
        densities: &Densities,
        margin: f64,
    ) {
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
        // The ember's geometry is constant inside one pass (deliveries move
        // heat, never mass): measured once, shared by every heap's live
        // delivery so a pass over many heaps re-reads temperatures only.
        let mass = solid.mass();
        let two =
            creeer_sim::heat_state::min_thickness(solid) > creeer_sim::heat_state::TWO_NODE_OVER_M;
        let shell_kg = if two {
            creeer_sim::heat_state::SHELL_FRACTION * mass
        } else {
            mass
        };
        let area_m2 = creeer_sim::heat_state::surface_area(solid);
        if !(mass.is_finite() && mass > 0.0 && area_m2.is_finite() && area_m2 > 0.0) {
            return;
        }
        let mut plan: Vec<EntityId> = Vec::new();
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
            plan.push(*bid);
        }
        // Deliver one heap at a time, the ember's live surface temperature
        // re-read after each delivery: a pass that cools the ember inside
        // itself must not keep paying the pass-start temperature to the
        // next heap (a heap overshooting the ember's live temperature, the
        // ember overcooling below the heaps). Entity order, no randomness.
        let geom = EmberGeom { shell_kg, area_m2 };
        for &bid in &plan {
            self.ember_deliver_live(id, bid, dt, densities, margin, &geom);
        }
    }

    /// One heap's live delivery: the ember's surface temperature, conductance
    /// and enthalpy are read now (after earlier deliveries cooled it), the
    /// heap's own state now, and the capped `q` moves exactly.
    pub(super) fn ember_deliver_live(
        &mut self,
        id: EntityId,
        bid: EntityId,
        dt: f64,
        densities: &Densities,
        margin: f64,
        geom: &EmberGeom,
    ) {
        let Some(i) = self.index(self.compound_root_of(id)) else {
            return;
        };
        let Some(solid) = self.solids.bodies.get(&id) else {
            return;
        };
        let Some(row) = densities.material(&solid.material) else {
            return;
        };
        let t_hot = solid.heat.surface_k;
        if !t_hot.is_finite() {
            return;
        }
        let cp_hot = row.specific_heat.at(t_hot);
        let k_hot = row.conductivity.at(t_hot);
        let enthalpy = creeer_thermal::Enthalpy::new(&row.specific_heat, row.melting);
        if !(k_hot.is_finite() && k_hot > 0.0 && cp_hot.is_finite() && cp_hot > 0.0) {
            return;
        }
        let Some(Item::Bulk(bulk)) = self.items.bodies.get(&bid) else {
            return;
        };
        if !(bulk.mass.is_finite() && bulk.mass > 0.0) {
            return;
        }
        let Some(name) = dominant_of(bulk) else {
            return;
        };
        let Some(brow) = densities.material(name) else {
            return;
        };
        if brow.reaction.is_none() {
            return;
        }
        let t_cold = bulk.temperature;
        if !(t_cold.is_finite() && t_cold < t_hot) {
            return;
        }
        let Some(j) = self.index(bid) else {
            return;
        };
        if !self.world.touches_body(i, j, margin) {
            return;
        }
        let d_t = t_hot - t_cold;
        let vol = bulk.volume();
        if !(vol.is_finite() && vol > 0.0) {
            return;
        }
        // Contact conductance G = k * A / L (W/K): the ember's conductivity
        // at its surface temperature, a patch at the heap's volume scale
        // capped by the ember's own exterior area, over a labelled modelling
        // contact gap (ADR addendum, ember-to-bulk conduction).
        let scale = creeer_math::det::cbrt(vol);
        let patch = (scale * scale).min(geom.area_m2);
        let g_w_per_k = k_hot * patch / CONTACT_GAP_M;
        let q = g_w_per_k * d_t * dt;
        let cp_cold = brow.specific_heat.at(t_cold);
        if !(q.is_finite() && q > 0.0 && cp_cold.is_finite() && cp_cold > 0.0) {
            return;
        }
        // Clamps: the heap never passes the ember (its own heat capacity
        // share of the gap), and the ember's surface shell never gives
        // more than its share of the gap holds in enthalpy.
        let q_cap_equal = d_t * bulk.mass * cp_cold;
        let avail = geom.shell_kg * (enthalpy.at(t_hot) - enthalpy.at(t_cold));
        let q_cap_hot = if avail.is_finite() && avail > 0.0 {
            avail
        } else {
            d_t * geom.shell_kg * cp_hot
        };
        let q = q.min(q_cap_equal).min(q_cap_hot);
        if q <= 0.0 {
            return;
        }
        self.ember_deliver(id, bid, q, t_hot, densities);
    }

    /// Delivers one capped conduction `q` J from glowing solid `id` into heap
    /// `bid`: exact joules move (the ember's surface shell loses what the heap
    /// gains), clamped so the heap never passes the ember.
    pub(super) fn ember_deliver(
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
                && (e.site.bed_temperature_k() >= crate::world::hot_site::SLEEP_K
                    || e.site.charge_temperature_k() >= crate::world::hot_site::SLEEP_K)
        });
        if site_awake {
            let total: f64 = self
                .hot
                .entries
                .iter()
                .find(|e| e.bed == bid)
                .map(|e| e.site.hearth.lumps.iter().map(|h| h.lump.mass_kg()).sum())
                .unwrap_or(0.0);
            if !(total.is_finite() && total > 0.0) {
                // The awake bed's lumps hold no mass to receive: refusing the
                // heap keeps the ember's joules (LAWS 3) instead of dropping
                // them on zero-mass matter.
                return;
            }
            if let Some(entry) = self.hot.entries.iter_mut().find(|e| e.bed == bid) {
                for h in &mut entry.site.hearth.lumps {
                    h.lump.add_sensible_j(q_eff * h.lump.mass_kg() / total);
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

/// Modelling contact gap (m) of the ember-to-bulk conduction link: the labelled
/// L of G = k*A/L, not a material constant (ADR addendum, ember-to-bulk).
const CONTACT_GAP_M: f64 = 0.01;

/// The ember's pass-constant geometry: its surface shell's mass (kg) and its
/// exterior area (m2), measured once per pass and shared by every heap's
/// live delivery (deliveries move heat, never mass).
pub(super) struct EmberGeom {
    shell_kg: f64,
    area_m2: f64,
}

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
        let shell = creeer_sim::heat_state::SHELL_FRACTION * mass;
        let h = enthalpy.at(heat.surface_k) - joules / shell;
        heat.surface_k = enthalpy.temperature(h, heat.surface_k);
    } else {
        let total = creeer_sim::heat_state::enthalpy_joules(material, mass, heat) - joules;
        let t = enthalpy.temperature(total / mass, heat.surface_k);
        heat.surface_k = t;
        heat.core_k = t;
    }
}
