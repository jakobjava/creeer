//! Hot-site registry construction (fix round 1 B1): the reduction
//! pack table is attempted exactly once, at world construction,
//! reusing the startup species table — never inside a tick (LAWS 11:
//! a 719 KB species re-parse in a 10 Hz step, retried per step on
//! failure, breached the worst-tick budget). The outcome (table or
//! cached failure) is stored for the registry's life; the step path
//! only reads it.

use super::hot_site::HotSite;
use super::hot_site_data::ReductionTable;
use super::hot_site_discover::Discovered;
use super::hot_site_discover::{HotSites, SiteKey};
use super::hot_site_shaft::ShaftSite;
use super::hot_site_shaft_data::ShaftParams;
use super::hot_site_shaft_discover::ShaftDiscovered;
use creeer_data::Data;
use creeer_materials::MaterialTable;
use creeer_materials::species::SpeciesTable;
use creeer_net::entity::EntityId;

impl HotSites {
    /// Attempts the reduction table once and caches the outcome
    /// permanently (success or failure): `reduction` becomes
    /// `Some(table)` or `Some(None)`. Called at world construction
    /// with the startup species table and the world's material rows;
    /// `materials: None` (no densities loaded) refuses without a
    /// parse. No production caller runs this twice.
    pub(super) fn attempt_reduction(
        &mut self,
        data: &Data,
        species: &SpeciesTable,
        materials: Option<&MaterialTable>,
    ) {
        #[cfg(test)]
        self.reduction_builds.set(self.reduction_builds.get() + 1);
        self.reduction = Some(match materials {
            Some(m) => ReductionTable::from_data_with_species(data, species.clone(), m).ok(),
            None => None,
        });
    }

    /// Attempts the shaft parameters once and caches the outcome
    /// (the S4 twin of `attempt_reduction`): `shaft_params` becomes
    /// `Some(params)` or `Some(None)`. Called at world construction.
    pub(super) fn attempt_shaft(&mut self, data: &Data, materials: Option<&MaterialTable>) {
        #[cfg(test)]
        self.shaft_builds.set(self.shaft_builds.get() + 1);
        self.shaft_params = Some(match materials {
            Some(m) => ShaftParams::from_data_with_materials(data, m).ok(),
            None => None,
        });
    }
}

/// A cached site and the bed row its write-back heat capacity reads.
#[derive(Debug)]
pub(super) struct Entry {
    /// The vessel in the fire, if there is one.
    pub(super) crucible: Option<EntityId>,
    pub(super) solid: EntityId,
    pub(super) bed: EntityId,
    pub(super) bed_row: String,
    pub(super) site: HotSite,
    /// The bed bulk's mass (kg) and temperature (K) the site was built from,
    /// until it first writes back: equal lumps sum to them only within
    /// rounding, and an unlit bed must not be rebuilt every pass for that.
    pub(super) built_from: (f64, f64),
    /// Parked-step credit (s): an unobserved site accumulates the
    /// 10 Hz calls' dt here and steps once per parked second
    /// (`hot_site_parked.rs`); an observed site holds it at zero.
    pub(super) parked_credit_s: f64,
}

impl Entry {
    pub(super) fn key(&self) -> SiteKey {
        (self.crucible, self.solid, self.bed)
    }

    /// Whether the bed's matter moved under this site (the bed half of
    /// [`Self::stale`]).
    #[allow(clippy::float_cmp)] // bit-exact sync compares, see `stale`
    pub(super) fn bed_moved(&self, d: &Discovered) -> bool {
        let now = (d.bed_bulk.mass, d.bed_bulk.temperature);
        d.bed_row != self.bed_row
            || (now != (self.site.bed_mass_kg(), self.site.bed_temperature_k())
                && now != self.built_from)
    }

    /// Whether the matter moved under this site (a pour, a feeding, a
    /// burning correction from outside): bit-exact compares over
    /// every field the write-back copies — the whole charge bulk
    /// (mass, composition, temperature, heat capacity, grain, bulk
    /// density, phase; fix round 1 B2: a composition-only change at
    /// equal mass/temperature must rebuild, never be reverted) plus
    /// the bed row and its written mass/temperature. Any difference
    /// at all is external matter moving, by construction.
    pub(super) fn stale(&self, d: &Discovered) -> bool {
        (d.vessel.as_ref()).is_some_and(|v| v.charge != *self.site.charge_bulk())
            || self.bed_moved(d)
    }
}

/// A cached shaft site (S4) and its last written inside bulks (the
/// stale snapshot: nodes top-first, then bloom, slag, residue).
#[derive(Debug)]
pub(super) struct ShaftEntry {
    pub(super) piece: EntityId,
    pub(super) solid: EntityId,
    pub(super) bed: EntityId,
    pub(super) bed_row: String,
    pub(super) site: ShaftSite,
    pub(super) snapshot: Vec<creeer_sim::items::Bulk>,
}

impl ShaftEntry {
    pub(super) fn key(&self) -> (EntityId, EntityId, EntityId) {
        (self.piece, self.solid, self.bed)
    }

    /// Whether the matter moved under this site: the whole written
    /// inside-bulk set (bit-exact), the bed row, or the bed's
    /// written mass/temperature differs from the discovered matter.
    #[allow(clippy::float_cmp)] // bit-exact sync compares, as Entry::stale
    pub(super) fn stale(&self, d: &ShaftDiscovered) -> bool {
        d.inside_bulks != self.snapshot
            || d.bed_row != self.bed_row
            || d.bed_bulk.mass != self.site.bed_mass_kg()
            || d.bed_bulk.temperature != self.site.bed_temperature_k()
    }
}
