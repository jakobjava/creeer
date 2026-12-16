//! Hot-site discovery, registry and tick stepping (G3.2 S2, ADR-0056): a site
//! is derived from matter, never declared (LAWS 7). The rule (v1): a crucible
//! candidate holds a positive-mass bulk inside its hollow piece, seated on a
//! built solid (contact band in `hot_site_seat.rs` — labelled geometry, not a
//! gameplay threshold); the bed is a bulk seated on the same solid whose
//! dominant constituent names a reaction row. One bed+crucible per solid.
//! The registry caches the evolving parcel per site key; matter is the truth
//! — a bulk change rebuilds the site. Charges write back every awake step; save v36 also persists the parcel (`hot_site_parked.rs`). The hearth solid's own heat is untouched in v1; airflow is 0 until an air mover.

use super::hot_site_registry::{Entry, ShaftEntry};
use super::hot_site_seat::{Seat, dominant, frame, heap_half, projected, solid_geom};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_sim::items::{Bulk, Form, Item, Piece};

/// One discovered site's matter, cloned out for building/sync checks.
pub(super) struct Discovered {
    pub(super) crucible: EntityId,
    pub(super) solid: EntityId,
    pub(super) bed: EntityId,
    pub(super) charge: Bulk,
    pub(super) bed_bulk: Bulk,
    pub(super) piece: Piece,
    pub(super) bed_row: String,
    pub(super) solid_row: String,
    pub(super) top_area_m2: f64,
    pub(super) solid_volume_m3: f64,
    pub(super) surface_area_m2: f64,
    pub(super) thickness_m: f64,
}

impl Discovered {
    fn key(&self) -> (EntityId, EntityId, EntityId) {
        (self.crucible, self.solid, self.bed)
    }
}

/// The world's hot sites: derived each call, cached between calls.
#[derive(Debug, Default)]
pub(super) struct HotSites {
    pub(super) entries: Vec<Entry>,
    /// Membership cache of the last 10 Hz pass (laying never re-discovers).
    pub(super) members: std::collections::BTreeSet<EntityId>,
    /// Test-only discovery counter: proves the per-tick path runs none.
    #[cfg(test)]
    discoveries: std::cell::Cell<u64>,
    /// Reduction table (S3): built once, cached (inner `None` = load failure).
    pub(super) reduction: Option<Option<super::hot_site_data::ReductionTable>>,
    /// Test-only counter of reduction-table build attempts (B1).
    #[cfg(test)]
    pub(super) reduction_builds: std::cell::Cell<u64>,
    /// Discovered shaft sites (S4), cached between calls like `entries`.
    pub(super) shaft_entries: Vec<ShaftEntry>,
    /// Shaft pack parameters (S4): built once like `reduction`.
    pub(super) shaft_params: Option<Option<super::hot_site_shaft_data::ShaftParams>>,
    #[cfg(test)]
    pub(super) shaft_builds: std::cell::Cell<u64>,
    /// Saved hearths awaiting their site's build (`hot_site_parked.rs`).
    pub(super) pending: Vec<creeer_sim::save::SavedHearth>,
}

/// The charge bulk discovery picks: first positive-mass bulk.
fn charge_bulk(items: &[Item]) -> Option<&Bulk> {
    items.iter().find_map(|i| match i {
        Item::Bulk(b) if b.mass > 0.0 => Some(b),
        _ => None,
    })
}

/// [`charge_bulk`], mutably (the write-back side of the same pick).
fn charge_bulk_mut(items: &mut [Item]) -> Option<&mut Bulk> {
    items.iter_mut().find_map(|i| match i {
        Item::Bulk(b) if b.mass > 0.0 => Some(b),
        _ => None,
    })
}

impl ServerWorld {
    /// Whether `id` is a crucible/bed of the last pass (cache-only).
    pub(super) fn hot_site_member(&self, id: EntityId) -> bool {
        self.hot.members.contains(&id)
    }

    pub(super) fn pose(&self, id: EntityId) -> Option<(DVec3, DQuat)> {
        let i = self.index(id)?;
        let s = &self.world.bodies[i].structure;
        Some((s.position[0], s.orientation[0]))
    }

    /// The seat of body `id` on solid `sid` (projected range in `basis`).
    pub(super) fn seat_of(
        &self,
        id: EntityId,
        half: DVec3,
        scentre: DVec3,
        slo: DVec3,
        shi: DVec3,
        basis: (DVec3, DVec3, DVec3),
    ) -> Option<Seat> {
        let (centre, turn) = self.pose(id)?;
        let (lo, _) = projected(centre, turn, half, basis);
        let rel = centre - scentre;
        let rel_centre = DVec3::new(rel.dot(basis.0), rel.dot(basis.1), rel.dot(basis.2));
        Some(Seat {
            solid_lo: slo,
            solid_hi: shi,
            rel_centre,
            lo,
        })
    }

    /// First seated fuel bulk on the solid (dominant constituent names a row).
    pub(super) fn find_seated_bed(
        &self,
        scentre: DVec3,
        slo: DVec3,
        shi: DVec3,
        basis: (DVec3, DVec3, DVec3),
    ) -> Option<(EntityId, Bulk, String)> {
        let densities = self.items.densities.as_ref()?;
        for (bid, item) in &self.items.bodies {
            let Item::Bulk(b) = item else { continue };
            let Some(name) = dominant(b) else { continue };
            let Some(row) = densities.material(name) else {
                continue;
            };
            if row.reaction.is_none() || b.mass <= 0.0 {
                continue;
            }
            let Some(seat) = self.seat_of(*bid, heap_half(b), scentre, slo, shi, basis) else {
                continue;
            };
            if seat.seated() {
                return Some((*bid, b.clone(), name.to_owned()));
            }
        }
        None
    }

    /// Discovers hot sites from the matter now (see the module docs).
    fn discover_hot_sites(&self) -> Vec<Discovered> {
        #[cfg(test)]
        self.hot.discoveries.set(self.hot.discoveries.get() + 1);
        let Some(densities) = self.items.densities.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (sid, solid) in &self.solids.bodies {
            // Rooted standing pieces are never hearth matter while rooted
            // (GS-9): a forest's worth of pieces in this registry must not
            // be geometry-scanned every hot step (measured ~19 ms a step
            // for a 42-tree stand before this filter).
            if self.is_rooted_root(self.compound_root_of(*sid)) {
                continue;
            }
            if densities.material(&solid.material).is_none() {
                continue;
            }
            let Some((scentre, sturn)) = self.pose(*sid) else {
                continue;
            };
            let Some(basis) = frame(scentre) else {
                continue;
            };
            let Some(geom) = solid_geom(solid, scentre, sturn, basis) else {
                continue;
            };
            let (slo, shi) = (geom.slo, geom.shi);
            let top_area = geom.top_area_m2;
            let volume = geom.volume_m3;
            let surface = geom.surface_area_m2;
            let thickness = geom.thickness_m;
            if !(top_area > 0.0 && volume > 0.0 && surface > 0.0 && thickness > 0.0) {
                continue;
            }
            // Bed: first seated fuel bulk in entity order.
            let bed_found = self.find_seated_bed(scentre, slo, shi, basis);
            // Crucible: first seated hollow piece holding a bulk charge.
            let mut crucible_found: Option<(EntityId, Piece, Bulk)> = None;
            for (cid, item) in &self.items.bodies {
                let Item::Piece(p, inside) = item else {
                    continue;
                };
                if p.inside().is_none() || densities.material(&p.material).is_none() {
                    continue;
                }
                let Some(charge) = charge_bulk(inside).cloned() else {
                    continue;
                };
                let Form::Block { size } = p.form else {
                    continue;
                };
                // Shaft-shaped cavities are the bloomery's (S4), not
                // crucibles: one piece, one site kind (see
                // hot_site_shaft_discover).
                if super::hot_site_shaft_discover::shaft_shaped(p, inside) {
                    continue;
                }
                let Some(seat) = self.seat_of(*cid, size * 0.5, scentre, slo, shi, basis) else {
                    continue;
                };
                if seat.seated() {
                    crucible_found = Some((*cid, p.clone(), charge));
                    break;
                }
            }
            if let (Some((bed, bed_bulk, bed_row)), Some((crucible, piece, charge))) =
                (bed_found, crucible_found)
            {
                out.push(Discovered {
                    crucible,
                    solid: *sid,
                    bed,
                    charge,
                    bed_bulk,
                    piece,
                    bed_row,
                    solid_row: solid.material.clone(),
                    top_area_m2: top_area,
                    solid_volume_m3: volume,
                    surface_area_m2: surface,
                    thickness_m: thickness,
                });
            }
        }
        out
    }

    /// One 10 Hz hot-site step: sync, step sites, write matter back.
    pub(super) fn hot_sites_step(&mut self, dt: f64) {
        let discs = self.discover_hot_sites();
        self.hot.members = discs.iter().flat_map(|d| [d.crucible, d.bed]).collect();
        let Some(densities) = self.items.densities.as_ref() else {
            return;
        };
        let table = densities.materials();
        // B1: table attempted at construction, cached; step path never parses.
        if self.hot.reduction.is_none() {
            self.hot.reduction = Some(None);
        }
        let reduction = self.hot.reduction.as_ref().and_then(|o| o.as_ref());
        // Saved hearths ride out of the registry while entries are
        // built (disjoint borrows), and back in below.
        let mut pending = std::mem::take(&mut self.hot.pending);
        // Stashes for beds whose matter is gone are dropped (ids are
        // never reused, so a dead bed's parcel can only be waste).
        pending.retain(|h| self.items.bodies.contains_key(&EntityId(h.bed)));
        // Entries discovery no longer finds (parked away, unseated)
        // stash their parcel pending (fix round 1, minor 2): waking
        // restores it exactly if the bulk still matches, and the
        // stash itself persists through saves (`persist.rs`).
        let mut kept: Vec<Entry> = Vec::with_capacity(self.hot.entries.len());
        for e in self.hot.entries.drain(..) {
            if discs.iter().any(|d| d.key() == e.key()) {
                kept.push(e);
            } else if !pending.iter().any(|h| h.bed == e.bed.0) {
                let (airflow, exchange, emissivity) = e.site.site_fields();
                pending.push(creeer_sim::save::SavedHearth {
                    bed: e.bed.0,
                    airflow_m3_s: airflow,
                    exchange_area_m2: exchange,
                    crucible_emissivity: emissivity,
                    state: e.site.hearth_snapshot(),
                });
            }
        }
        self.hot.entries = kept;
        let mut drop_keys: Vec<(EntityId, EntityId, EntityId)> = Vec::new();
        for d in &discs {
            match self.hot.entries.iter().position(|e| e.key() == d.key()) {
                Some(i) => {
                    if self.hot.entries[i].stale(d) {
                        match super::hot_site_build::build_hot_site(d, densities, table, reduction)
                        {
                            Some(mut site) => {
                                super::hot_site_parked::apply_pending(
                                    &mut pending,
                                    d.bed,
                                    &mut site,
                                    d.bed_bulk.mass,
                                    d.bed_bulk.temperature,
                                    densities.material(&d.bed_row),
                                );
                                self.hot.entries[i].site = site;
                                // Parked credit is the entry's clock, not
                                // site state: rebuilds keep it (else an
                                // unsynced bulk rebuilding each call never steps).
                                self.hot.entries[i].bed_row = d.bed_row.clone();
                            }
                            // B2: unbuildable replacement matter drops the
                            // old site (never write its stale bulk over).
                            None => drop_keys.push(self.hot.entries[i].key()),
                        }
                    }
                }
                None => {
                    if let Some(mut site) =
                        super::hot_site_build::build_hot_site(d, densities, table, reduction)
                    {
                        super::hot_site_parked::apply_pending(
                            &mut pending,
                            d.bed,
                            &mut site,
                            d.bed_bulk.mass,
                            d.bed_bulk.temperature,
                            densities.material(&d.bed_row),
                        );
                        self.hot.entries.push(Entry {
                            crucible: d.crucible,
                            solid: d.solid,
                            bed: d.bed,
                            bed_row: d.bed_row.clone(),
                            site,
                            parked_credit_s: 0.0,
                        });
                    }
                }
            }
        }
        if !drop_keys.is_empty() {
            self.hot.entries.retain(|e| !drop_keys.contains(&e.key()));
        }
        self.hot.pending = pending;
        // Parked flags measured before the step loop's mutable borrow.
        let parked_flags: Vec<bool> = self
            .hot
            .entries
            .iter()
            .map(|e| self.site_parked(e.solid))
            .collect();
        // Step, collecting write-backs first (the items borrow then ends
        // before the world items are mutated below).
        struct Done {
            crucible: EntityId,
            bed: EntityId,
            charge: Bulk,
            bed_mass: f64,
            bed_temp: f64,
            bed_row: String,
        }
        let mut done: Vec<Done> = Vec::new();
        for (e, parked) in self.hot.entries.iter_mut().zip(&parked_flags) {
            let out = e.step_site(dt, table, *parked);
            if !out.asleep {
                done.push(Done {
                    crucible: e.crucible,
                    bed: e.bed,
                    charge: e.site.charge_bulk().clone(),
                    bed_mass: e.site.bed_mass_kg(),
                    bed_temp: e.site.bed_temperature_k(),
                    bed_row: e.bed_row.clone(),
                });
            }
        }
        for w in done {
            // The whole charge bulk (S3: mass and composition move as
            // reactions convert species and gases leave; the S2 fields
            // ride along bit-for-bit on the metal-charge path).
            if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&w.crucible)
                && let Some(b) = charge_bulk_mut(inside)
            {
                *b = w.charge.clone();
            }
            // The crucible body's solver mass follows its item mass (the
            // bed invariant's other instance: conversion changes the
            // charge's mass, and the body must carry it).
            if let Some(i) = self.index(w.crucible) {
                let mass = self.items.bodies[&w.crucible].mass();
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
            }
            if let Some(Item::Bulk(b)) = self.items.bodies.get_mut(&w.bed)
                && let Some(row) = densities.material(&w.bed_row)
            {
                b.mass = w.bed_mass;
                b.temperature = w.bed_temp;
                b.specific_heat = row.specific_heat.at(w.bed_temp);
            }
            // The bed's burnt mass must reach its physics body in the
            // same step (fix round 1, item 3): the `change_container`
            // invariant (items.rs) — solver mass follows item mass, one
            // path, here the bulk-body instance of it.
            if let Some(i) = self.index(w.bed) {
                let mass = self.items.bodies[&w.bed].mass();
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
            }
        }
        // Bloomery shafts (S4) step beside the crucible sites.
        self.shaft_sites_step(dt);
    }
}

#[cfg(test)]
#[path = "hot_site_fix_tests.rs"]
mod fix_tests;
#[cfg(test)]
#[path = "hot_site_parked_tests.rs"]
mod parked_tests;
#[cfg(test)]
#[path = "hot_site_round1_tests.rs"]
mod round1_tests;
#[cfg(test)]
#[path = "hot_site_discover_tests.rs"]
mod tests;
