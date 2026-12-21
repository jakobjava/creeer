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

#[path = "ignition_conduction.rs"]
mod ignition_conduction;
#[path = "ignition_ember.rs"]
mod ignition_ember;
use creeer_sim::items::kit::Densities;
use creeer_sim::items::{Bulk, Item};
pub(super) use ignition_ember::EmberStates;

/// Spark reach (m): a receiver whose nearest bounding surface is this far
/// from the struck hit point receives sparks (surface-aware: the centre may
/// sit past this, LAWS 4).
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
            // Eligible before the budget splits (LAWS 3): a receiver that
            // cannot hold the joules -- zero mass, no heat capacity -- never
            // consumes a share, so deliverable spark energy is never silently
            // discarded on an ineligible candidate.
            let mass = solid.mass();
            let cp = row.specific_heat.at(solid.heat.surface_k);
            if !(mass.is_finite() && mass > 0.0 && cp.is_finite() && cp > 0.0) {
                continue;
            }
            let Some(gap) = self.spark_surface_gap(*id, hit_world) else {
                continue;
            };
            if gap > SPARK_REACH_M {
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
            // Eligible before the budget splits (LAWS 3): zero mass or no
            // heat capacity cannot hold joules; an awake site whose bed lumps
            // hold no mass would drop its share, so none of these consume a
            // share of `spark_j`.
            let mass = bulk.mass;
            let cp = row.specific_heat.at(bulk.temperature);
            if !(mass.is_finite() && mass > 0.0 && cp.is_finite() && cp > 0.0) {
                continue;
            }
            if let Some(total) = self.spark_awake_bed_lumps(*id)
                && !(total.is_finite() && total > 0.0)
            {
                continue;
            }
            let Some(gap) = self.spark_surface_gap(*id, hit_world) else {
                continue;
            };
            if gap > SPARK_REACH_M {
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

    /// The gap (m) from `hit_world` to the nearest bounding surface of entity
    /// `id`'s physics body: each shape's ball around its node, the real shape
    /// bounding radius read from [`World::bodies`]' shapes (LAWS 4: the shape
    /// you collide with), floored at zero inside it. A receiver whose centre
    /// sits past [`SPARK_REACH_M`] still receives when its surface is within
    /// reach.
    fn spark_surface_gap(&self, id: EntityId, hit_world: DVec3) -> Option<f64> {
        let i = self.index(id)?;
        let body = &self.world.bodies[i];
        let mut gap = f64::INFINITY;
        for (node, shape) in &body.shapes {
            let centre = body.structure.position[*node];
            gap = gap.min((centre - hit_world).length() - shape.bounding_radius());
        }
        if body.shapes.is_empty() {
            let (centre, _) = self.pose(id)?;
            gap = (centre - hit_world).length();
        }
        Some(gap.max(0.0))
    }

    /// The bed lumps' total mass (kg) of bulk `id` when it is the bed of a
    /// live awake hot site, else None: a spark share fed to zero-mass lumps
    /// would drop, so receivers whose awake bed holds no mass are refused
    /// before the budget splits (LAWS 3).
    fn spark_awake_bed_lumps(&self, id: EntityId) -> Option<f64> {
        let awake = self.hot.entries.iter().any(|e| {
            e.bed == id
                && (e.site.bed_temperature_k() >= super::hot_site::SLEEP_K
                    || e.site.charge_temperature_k() >= super::hot_site::SLEEP_K)
        });
        if !awake {
            return None;
        }
        let total: f64 = self
            .hot
            .entries
            .iter()
            .find(|e| e.bed == id)
            .map(|e| e.site.hearth.lumps.iter().map(|h| h.lump.mass_kg()).sum())
            .unwrap_or(0.0);
        Some(total)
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
        self.record_spark_spot(id, q, densities);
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
}

/// The dominant constituent of a bulk heap by mass share (its material).
fn dominant_of(bulk: &Bulk) -> Option<&str> {
    bulk.composition
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, _)| name.as_str())
}

#[cfg(test)]
#[path = "ignition_tests.rs"]
mod ignition_tests;
#[cfg(test)]
#[path = "ignition_tests2.rs"]
mod ignition_tests2;
