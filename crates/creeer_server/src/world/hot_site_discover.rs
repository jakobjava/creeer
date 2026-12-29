//! Hot-site discovery, registry and stepping (G3.2 S2, ADR-0056): derived from
//! matter (a reaction-row bulk seated on a solid, with any hollow piece holding
//! a bulk beside it: ADR-0127), cached between 10 Hz passes (`hot_site_sync.rs`),
//! synced to bulks, persisted in save v36.
use super::hot_site_charge::charge_in;
use super::hot_site_registry::{Entry, ShaftEntry};
use super::hot_site_seat::{Seat, body_seat, dominant, frame, projected, solid_geom};
use super::hot_site_sync::Written;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_sim::items::{Bulk, Form, Item, Piece};

/// One discovered site's matter, cloned out for building/sync checks.
#[derive(Clone)]
pub(super) struct Discovered {
    /// The hollow piece on the hearth and what it holds, if there is one.
    pub(super) vessel: Option<Vessel>,
    pub(super) solid: EntityId,
    pub(super) bed: EntityId,
    pub(super) bed_bulk: Bulk,
    pub(super) bed_row: String,
    pub(super) solid_row: String,
    pub(super) top_area_m2: f64,
    pub(super) solid_volume_m3: f64,
    pub(super) surface_area_m2: f64,
    pub(super) thickness_m: f64,
}

/// A hollow piece seated beside the bed, with the bulk it holds.
#[derive(Clone)]
pub(super) struct Vessel {
    pub(super) crucible: EntityId,
    pub(super) piece: Piece,
    pub(super) charge: Bulk,
    /// Whole pieces are part of the charge (`hot_site_charge.rs`).
    pub(super) pieces: bool,
}

impl Discovered {
    pub(super) fn key(&self) -> SiteKey {
        let vessel = self.vessel.as_ref().map(|v| v.crucible);
        (vessel, self.solid, self.bed)
    }
}

/// What a site is made of: the vessel (if any), the solid under it, the bed.
pub(super) type SiteKey = (Option<EntityId>, EntityId, EntityId);

/// The world's hot sites: derived each call, cached between calls.
#[derive(Debug, Default)]
pub(super) struct HotSites {
    pub(super) entries: Vec<Entry>,
    /// Membership cache of the last 10 Hz pass (laying never re-discovers).
    pub(super) members: std::collections::BTreeSet<EntityId>,
    #[cfg(test)]
    discoveries: std::cell::Cell<u64>,
    /// Reduction table (S3): built once, cached (inner `None` = load failure).
    pub(super) reduction: Option<Option<super::hot_site_data::ReductionTable>>,
    #[cfg(test)]
    pub(super) reduction_builds: std::cell::Cell<u64>,
    pub(super) shaft_entries: Vec<ShaftEntry>,
    /// Beds under a shaft in the last pass (the shaft burns them).
    pub(super) shaft_beds: std::collections::BTreeSet<EntityId>,
    pub(super) shaft_params: Option<Option<super::hot_site_shaft_data::ShaftParams>>,
    #[cfg(test)]
    pub(super) shaft_builds: std::cell::Cell<u64>,
    /// Saved hearths awaiting their site's build (`hot_site_parked.rs`).
    pub(super) pending: Vec<creeer_sim::save::SavedHearth>,
}

/// The charge bulk discovery picks: first positive-mass bulk.
pub(super) fn charge_bulk(items: &[Item]) -> Option<&Bulk> {
    items.iter().find_map(|i| match i {
        Item::Bulk(b) if b.mass > 0.0 => Some(b),
        _ => None,
    })
}

/// [`charge_bulk`], mutably (the write-back side of the same pick).
pub(super) fn charge_bulk_mut(items: &mut [Item]) -> Option<&mut Bulk> {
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
            let Some(i) = self.index(*bid) else { continue };
            let Some(seat) = body_seat(&self.world.bodies[i], scentre, slo, shi, basis) else {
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
            // GS-9: rooted pieces are never hearths (42-tree stand: ~19 ms/step unfiltered).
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
            let Some((bed, bed_bulk, bed_row)) = self.find_seated_bed(scentre, slo, shi, basis)
            else {
                continue;
            };
            // A bed burns once: under a shaft it is the shaft's, and one
            // lying over two solids belongs to the first.
            if self.hot.shaft_beds.contains(&bed) || out.iter().any(|d: &Discovered| d.bed == bed) {
                continue;
            }
            // Crucible: first seated hollow piece holding a bulk charge.
            let mut vessel: Option<Vessel> = None;
            for (cid, item) in &self.items.bodies {
                let Item::Piece(p, inside) = item else {
                    continue;
                };
                if p.inside().is_none() || densities.material(&p.material).is_none() {
                    continue;
                }
                let Some((charge, pieces)) = charge_in(inside, densities) else {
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
                    vessel = Some(Vessel {
                        crucible: *cid,
                        piece: p.clone(),
                        charge,
                        pieces,
                    });
                    break;
                }
            }
            out.push(Discovered {
                vessel,
                solid: *sid,
                bed,
                bed_bulk,
                bed_row,
                solid_row: solid.material.clone(),
                top_area_m2: top_area,
                solid_volume_m3: volume,
                surface_area_m2: surface,
                thickness_m: thickness,
            });
        }
        out
    }
    /// One 10 Hz hot-site step: sync, step sites, write matter back.
    pub(super) fn hot_sites_step(&mut self, dt: f64) {
        let mut discs = self.discover_hot_sites();
        if let Some(densities) = self.items.densities.clone() {
            self.take_up_pieces(&mut discs, &densities);
        }
        self.hot.members = (discs.iter())
            .flat_map(|d| {
                d.vessel
                    .as_ref()
                    .map(|v| v.crucible)
                    .into_iter()
                    .chain([d.bed])
            })
            .collect();
        let densities_owned = self.items.densities.clone();
        let Some(densities) = densities_owned.as_ref() else {
            return;
        };
        let table = densities.materials();
        // B1: table attempted at construction, cached; step path never parses.
        if self.hot.reduction.is_none() {
            self.hot.reduction = Some(None);
        }
        let reduction = self.hot.reduction.as_ref().and_then(|o| o.as_ref());
        // Disjoint borrows: the registry leaves while its sites build.
        let mut hot = std::mem::take(&mut self.hot.entries);
        let mut pending = std::mem::take(&mut self.hot.pending);
        // Stashes for beds whose matter is gone are dropped (ids are never
        // reused, so a dead bed's parcel can only be waste).
        pending.retain(|h| self.items.bodies.contains_key(&EntityId(h.bed)));
        super::hot_site_sync::sync(&mut hot, &mut pending, &discs, densities, reduction);
        self.hot.entries = hot;
        self.hot.pending = pending;
        self.take_in_laid_fuel();
        let routed = self.routed_airflows(dt); // live-hook routing (`heat_live.rs`)
        // Parked flags measured before the step loop's mutable borrow.
        let parked_flags: Vec<bool> = self
            .hot
            .entries
            .iter()
            .map(|e| self.site_parked(e.solid))
            .collect();
        let views: Vec<(
            Option<super::hot_site_view::VesselView>,
            Option<super::hot_site_view::BedView>,
        )> = self
            .hot
            .entries
            .iter()
            .map(|e| {
                let bv = self.pose(e.bed).map(|(c, _)| {
                    let up = c.normalize();
                    super::hot_site_view::BedView {
                        centre: c,
                        up,
                        row: e.bed_row.clone(),
                    }
                });
                let vv = e.crucible.and_then(|c| {
                    let (centre, turn) = self.pose(c)?;
                    let Item::Piece(p, _) = self.items.bodies.get(&c)? else {
                        return None;
                    };
                    let Form::Block { size } = p.form else {
                        return None;
                    };
                    Some(super::hot_site_view::VesselView {
                        centre,
                        half: size * 0.5,
                        turn,
                    })
                });
                (vv, bv)
            })
            .collect();
        for (e, (vv, bv)) in self.hot.entries.iter_mut().zip(views) {
            e.site.set_views(vv, bv);
        }
        let mut done: Vec<Written> = Vec::new();
        for (idx, (e, parked)) in self.hot.entries.iter_mut().zip(&parked_flags).enumerate() {
            let default_flow = e.site.airflow_m3_s();
            if let Some(q) = routed[idx] {
                e.site.set_airflow_m3_s(q);
            }
            let out = e.step_site(dt, table, *parked);
            e.site.set_airflow_m3_s(default_flow);
            if !out.asleep {
                done.push(e.written());
            }
        }
        for w in done {
            self.write_site_back(w, densities);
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
pub(super) mod tests;
