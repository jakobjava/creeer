//! Hot-site discovery, registry and tick stepping (G3.2 S2, ADR-0056): a site
//! is derived from matter, never declared (LAWS 7). The rule (v1): a crucible
//! candidate holds a positive-mass bulk inside its hollow piece; its body is
//! seated on a built solid (centre over the footprint in the solid's tangent
//! frame, bottom within the `hot_site_seat.rs` contact band of the top — a
//! measurement tolerance for resting bodies and the v1 AABB shapes, labelled
//! geometry, not a gameplay threshold); the bed is a bulk seated on the same
//! solid whose dominant constituent names a reaction row. One bed+crucible
//! per solid (first in entity order); shared-bed waits (future-improvements).
//! The registry caches the evolving parcel per site key; matter is the truth
//! — a bulk mass/temperature change rebuilds the site from it. Charges write
//! back (temperature/phase/cp) and bed bulks (mass/temperature) every awake
//! step; save v35 also persists the parcel itself (`hot_site_parked.rs`).
//! The hearth solid's own heat is untouched in v1; airflow is 0 until an air
//! mover is discovered (the bellows branch feeds `airflow_m3_s`).

use super::hot_site_registry::Entry;
use super::hot_site_seat::{Seat, dominant, frame, heap_half, projected};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::{min_thickness, surface_area};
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
    /// Crucible/bed ids of the last 10 Hz discovery pass: the membership cache
    /// `hot_site_member` answers from, so laying never re-runs discovery
    /// (fix round 1; LAWS 11). Refreshed only in `hot_sites_step`.
    members: std::collections::BTreeSet<EntityId>,
    /// Test-only discovery counter: proves the per-tick path runs no discovery.
    #[cfg(test)]
    discoveries: std::cell::Cell<u64>,
    /// Reduction table (S3): attempted once at construction, cached for
    /// life (outer `None` = never attempted; inner `None` = load failure).
    /// The step path never parses.
    pub(super) reduction: Option<Option<super::hot_site_data::ReductionTable>>,
    /// Test-only counter of reduction-table build attempts (B1):
    /// proves construction attempts once and steps parse zero times.
    #[cfg(test)]
    pub(super) reduction_builds: std::cell::Cell<u64>,
    /// Saved hearths awaiting their site's build (load + dropped-site
    /// stash, `hot_site_parked.rs`): consumed when the bulk still matches.
    pub(super) pending: Vec<creeer_sim::save::SavedHearth>,
}

/// The charge bulk discovery picks: first positive-mass bulk (write-back
/// uses the same predicate — one definition, heat lands where built).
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
    /// Whether `id` is a crucible/bed of the last discovery pass (never laid
    /// as scenery then; `laid.rs`). Cache-only: per-tick, never re-discovers.
    pub(super) fn hot_site_member(&self, id: EntityId) -> bool {
        self.hot.members.contains(&id)
    }

    pub(super) fn pose(&self, id: EntityId) -> Option<(DVec3, DQuat)> {
        let i = self.index(id)?;
        let s = &self.world.bodies[i].structure;
        Some((s.position[0], s.orientation[0]))
    }

    /// The seat of body `id` (local box `half`) on solid `sid` at `scentre`
    /// with projected range `(slo, shi)` in `basis`.
    fn seat_of(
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

    /// Discovers hot sites from the matter now (see the module docs).
    fn discover_hot_sites(&self) -> Vec<Discovered> {
        #[cfg(test)]
        self.hot.discoveries.set(self.hot.discoveries.get() + 1);
        let Some(densities) = self.items.densities.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (sid, solid) in &self.solids.bodies {
            if densities.material(&solid.material).is_none() {
                continue;
            }
            let Some((scentre, sturn)) = self.pose(*sid) else {
                continue;
            };
            let Some(basis) = frame(scentre) else {
                continue;
            };
            let Some((blo, bhi)) = solid.bounds() else {
                continue;
            };
            let shalf = (bhi - blo) * 0.5;
            let scentre_local = (blo + bhi) * 0.5;
            let (slo, shi) = {
                // Project corners about the body centre, shift by bounds offset.
                let (lo, hi) = projected(scentre, sturn, shalf, basis);
                let off = sturn * scentre_local;
                let o = DVec3::new(off.dot(basis.0), off.dot(basis.1), off.dot(basis.2));
                (lo + o, hi + o)
            };
            let top_area = (shi.x - slo.x) * (shi.y - slo.y);
            let volume = (shi.x - slo.x) * (shi.y - slo.y) * (shi.z - slo.z);
            let surface = surface_area(solid);
            let thickness = min_thickness(solid);
            if !(top_area > 0.0 && volume > 0.0 && surface > 0.0 && thickness > 0.0) {
                continue;
            }
            // Bed: first seated fuel bulk in entity order.
            let mut bed_found: Option<(EntityId, Bulk, String)> = None;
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
                    bed_found = Some((*bid, b.clone(), name.to_owned()));
                    break;
                }
            }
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

    /// One 10 Hz hot-site step: sync registry, step sites (parked rate when
    /// unobserved, `hot_site_parked.rs`), write heated matter back.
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
