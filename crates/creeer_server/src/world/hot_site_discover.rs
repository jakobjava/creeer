//! Hot-site discovery, registry and tick stepping (G3.2 S2, ADR-0056
//! addendum): a site is derived from matter, never declared (LAWS 7 — no
//! "furnace" flag anywhere). The rule, stated precisely (v1):
//!
//! - **Containment:** a crucible candidate is an item body holding a hollow
//!   piece (`Piece::inside` — a wall with an inside, a geometric property)
//!   whose held items include a bulk of positive mass (the charge).
//! - **Support:** the candidate's body is seated on a built solid: in the
//!   solid's tangent frame (radial up at the solid's centre, the planet
//!   frame the world itself uses), the body's centre projects inside the
//!   solid's footprint (its world AABB projected on the tangent plane) and
//!   its bottom rests within the contact band (hot_site_seat.rs) of
//!   the solid's top. The band is a measurement tolerance for resting,
//!   solver-settled bodies
//!   and the v1 AABB shapes (a heap's cone, a piece's box), labelled as
//!   such — geometry, not a gameplay threshold.
//! - **Bed:** a bulk item body seated on the same solid whose dominant
//!   constituent (by mass share) names a material row carrying reaction
//!   data (a fuel the hearth parcel can burn). One bed and one crucible
//!   per solid in v1 (first in entity order — `BTreeMap` order is the
//!   world's own deterministic order); a second crucible on one hearth
//!   waits for the shared-bed refinement (future-improvements).
//!
//! The registry caches the evolving parcel per site key so the gas/lump
//! history survives between calls; matter is the truth — if a bulk's mass
//! or temperature changes under a cached site (a player pours or feeds),
//! the site is rebuilt from the matter (the parcel history is the stated
//! v1 loss, like a lump's). Charges are written back (temperature, phase,
//! heat capacity) and bed bulks (mass, temperature) every awake step, so
//! a save holds the heated matter and sites rebuild on load from it. The
//! hearth solid's own heat state is untouched in v1 (wall nodes are the
//! fire step-7 refinement); the discovered airflow is 0 until an air
//! mover is discovered (the bellows branch feeds `airflow_m3_s`).

use super::hot_site_registry::Entry;
use super::hot_site_seat::{Seat, dominant, frame, heap_half, projected};
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::{min_thickness, surface_area};
use creeer_sim::items::{Bulk, Form, Item, Piece};

/// One discovered site's matter, cloned out of the world for building and
/// sync checks (bulks and the crucible piece; the solid contributes its
/// measured geometry numbers).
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
    /// Crucible/bed ids of the last 10 Hz discovery pass (built entries
    /// and discoverable-but-unbuildable matter alike): the membership
    /// cache `hot_site_member` answers from, so the per-tick laying path
    /// never re-runs discovery (fix round 1, item 1; LAWS 11 worst tick).
    /// Refreshed only inside `hot_sites_step`; at most one island stale.
    members: std::collections::BTreeSet<EntityId>,
    /// Test-only discovery counter (fix round 1, item 1): incremented by
    /// every `discover_hot_sites` run so tests can prove the per-tick
    /// path runs none. No production behaviour reads it.
    #[cfg(test)]
    discoveries: std::cell::Cell<u64>,
    /// The reduction pack table (S3): attempted once at world
    /// construction (`hot_site_registry.rs`, fix round 1 B1) and the
    /// outcome cached for life — outer `None` only before that
    /// attempt (a Default registry), inner `None` is a cached load
    /// failure (ore charges then form no site; data gaps refuse).
    /// The step path never parses.
    pub(super) reduction: Option<Option<super::hot_site_data::ReductionTable>>,
    /// Test-only counter of reduction-table build attempts (B1):
    /// proves construction attempts once and steps parse zero times.
    #[cfg(test)]
    pub(super) reduction_builds: std::cell::Cell<u64>,
    /// Saved hearth states awaiting their site's first build after
    /// a load (fire step 9, `hot_site_parked.rs`): consumed when
    /// the bed's site builds and the persisted bulk still matches.
    pub(super) pending: Vec<creeer_sim::save::SavedHearth>,
}

/// The charge bulk discovery picks inside a crucible: the first
/// positive-mass bulk. Write-back uses the same predicate (fix round 1,
/// item 2) — one definition, so heat can never land on a different bulk
/// than the site was built from.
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
    /// Whether `id` is a crucible or bed of the last 10 Hz discovery
    /// pass: such bodies are never laid as scenery while their site
    /// matter is discovered (see `laid.rs`). Cache-only — this runs per
    /// resting candidate per tick and must never re-run discovery; an
    /// unbuildable site (no entry ever) is covered by the cache alike.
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
                // Project the solid's own corners about its body centre,
                // then shift by the bounds centre's offset in the frame.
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

    /// One 10 Hz hot-site step beside the tick (ADR-0016's schedule): sync
    /// the registry to the discovered matter, step each awake site, write
    /// the heated matter back. Asleep sites write nothing (bit-identical).
    pub(super) fn hot_sites_step(&mut self, dt: f64) {
        let discs = self.discover_hot_sites();
        self.hot.members = discs.iter().flat_map(|d| [d.crucible, d.bed]).collect();
        let Some(densities) = self.items.densities.as_ref() else {
            return;
        };
        let table = densities.materials();
        // B1: the table was attempted at construction and its outcome
        // cached; the step path never parses. A registry that never
        // attempted (Default) caches a refusal here, once.
        if self.hot.reduction.is_none() {
            self.hot.reduction = Some(None);
        }
        let reduction = self.hot.reduction.as_ref().and_then(|o| o.as_ref());
        // Saved hearths ride out of the registry while entries are
        // built (disjoint borrows), and back in below.
        let mut pending = std::mem::take(&mut self.hot.pending);
        self.hot
            .entries
            .retain(|e| discs.iter().any(|d| d.key() == e.key()));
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
                                // The parked credit is the entry's
                                // observation clock, not site state: a
                                // rebuild (matter moved) does not reset
                                // it, or an unsynced bulk rebuilding
                                // every call would never step at all.
                                self.hot.entries[i].bed_row = d.bed_row.clone();
                            }
                            // B2: the replacement matter cannot build
                            // a site — drop the old one instead of
                            // letting it keep writing its stale bulk
                            // over the new matter.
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
        // Unobserved sites step at the parked rate (fire step 9):
        // flags are measured before the step loop's mutable borrow.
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
#[path = "hot_site_parked_tests.rs"]
mod parked_tests;
#[cfg(test)]
#[path = "hot_site_fix_tests.rs"]
mod fix_tests;
#[cfg(test)]
#[path = "hot_site_round1_tests.rs"]
mod round1_tests;
#[cfg(test)]
#[path = "hot_site_discover_tests.rs"]
mod tests;
