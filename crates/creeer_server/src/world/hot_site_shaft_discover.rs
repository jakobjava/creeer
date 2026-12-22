//! Bloomery shaft discovery, build and tick stepping (G3.2 S4,
//! ADR-0056 addendum): the S2 way, for a vertical stack —
//!
//! - **Containment:** a tall hollow block piece (local height
//!   greater than either horizontal edge: a geometric property,
//!   never a kind flag) whose inside items are all bulks (the
//!   node inventories, top first as charged), at least two, at
//!   least one positive-mass, at least one carrying a reduction
//!   or formation row species. A shaft-shaped piece is never a
//!   crucible (`hot_site_discover` skips it): one piece, one site.
//! - **Support:** the same seated rule as S2 (centre over the
//!   support solid's footprint, bottom within the contact band).
//! - **Bed:** a seated fuel bulk on the same solid (the S2 bed
//!   rule), representing the charcoal at the shaft base; the
//!   shaft feeds it from the bottom node's donor carbon.
//!
//! The inside-bulk convention (stated): node bulks top-first,
//! then bloom, slag, residue — the last three are the product
//! accumulators once a site has written back (a fresh stack of
//! five or more bulks rediscovered after external change reads
//! its last three as accumulators; the v1 limit, recorded).
//! Airflow is discovered 0 until an air mover is (the S2 seam).

use super::hot_site_build::bed_lumps;
use super::hot_site_data::ReductionTable;
use super::hot_site_registry::ShaftEntry;
use super::hot_site_seat::{frame, solid_geom};
use super::hot_site_shaft::{ShaftSetup, ShaftSite, empty_bulk};
use super::hot_site_shaft_data::ShaftParams;
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_sim::hearth::{Hearth, HearthConfig};
use creeer_sim::items::{Bulk, Form, Item, Piece};

/// Whether a piece is shaft-shaped (see module docs): tall, hollow,
/// and holding at least two bulks (any non-bulk inside disqualifies).
pub(super) fn shaft_shaped(piece: &Piece, inside: &[Item]) -> bool {
    let Form::Block { size } = piece.form else {
        return false;
    };
    if !(size.z > size.x && size.z > size.y) || piece.inside().is_none() {
        return false;
    }
    if inside.len() < 2 {
        return false;
    }
    let mut any_positive = false;
    for item in inside {
        match item {
            Item::Bulk(b) => any_positive |= b.mass > 0.0,
            _ => return false,
        }
    }
    any_positive
}

/// One discovered shaft's matter, cloned out of the world.
pub(super) struct ShaftDiscovered {
    pub(super) piece_id: EntityId,
    pub(super) solid: EntityId,
    pub(super) bed: EntityId,
    /// Every bulk inside the piece, in order (see the convention).
    pub(super) inside_bulks: Vec<Bulk>,
    pub(super) piece: Piece,
    pub(super) bed_bulk: Bulk,
    pub(super) bed_row: String,
    pub(super) solid_row: String,
    pub(super) top_area_m2: f64,
    pub(super) solid_volume_m3: f64,
    pub(super) surface_area_m2: f64,
    pub(super) thickness_m: f64,
}

impl ShaftDiscovered {
    fn key(&self) -> (EntityId, EntityId, EntityId) {
        (self.piece_id, self.solid, self.bed)
    }
}

impl ServerWorld {
    /// Shaft-shaped pieces carrying a row species, seated with a
    /// bed on a support solid (see module docs). No table, no sites.
    fn discover_shaft_sites(&self, reduction: Option<&ReductionTable>) -> Vec<ShaftDiscovered> {
        let Some(reduction) = reduction else {
            return Vec::new();
        };
        let Some(densities) = self.items.densities.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (sid, solid) in &self.solids.bodies {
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
            let bed_found = self.find_seated_bed(scentre, geom.slo, geom.shi, basis);
            let mut piece_found: Option<(EntityId, Piece, Vec<Bulk>)> = None;
            for (cid, item) in &self.items.bodies {
                let Item::Piece(p, inside) = item else {
                    continue;
                };
                if !shaft_shaped(p, inside) || densities.material(&p.material).is_none() {
                    continue;
                }
                let bulks: Vec<Bulk> = inside
                    .iter()
                    .filter_map(|i| match i {
                        Item::Bulk(b) => Some(b.clone()),
                        _ => None,
                    })
                    .collect();
                let carries_row = bulks.iter().any(|b| {
                    b.composition
                        .iter()
                        .any(|(name, _)| reduction.row(name).is_some())
                });
                if !carries_row {
                    continue;
                }
                let Form::Block { size } = p.form else {
                    continue;
                };
                let Some(seat) = self.seat_of(*cid, size * 0.5, scentre, geom.slo, geom.shi, basis)
                else {
                    continue;
                };
                if seat.seated() {
                    piece_found = Some((*cid, p.clone(), bulks));
                    break;
                }
            }
            if let (Some((bed, bed_bulk, bed_row)), Some((piece_id, piece, inside_bulks))) =
                (bed_found, piece_found)
            {
                out.push(ShaftDiscovered {
                    piece_id,
                    solid: *sid,
                    bed,
                    inside_bulks,
                    piece,
                    bed_bulk,
                    bed_row,
                    solid_row: solid.material.clone(),
                    top_area_m2: geom.top_area_m2,
                    solid_volume_m3: geom.volume_m3,
                    surface_area_m2: geom.surface_area_m2,
                    thickness_m: geom.thickness_m,
                });
            }
        }
        out
    }

    /// One 10 Hz shaft step beside the crucible sites: sync the
    /// registry to the discovered matter, step each awake shaft,
    /// write the nodes and accumulators back into the piece.
    pub(super) fn shaft_sites_step(&mut self, dt: f64) {
        if self.hot.shaft_params.is_none() {
            self.hot.shaft_params = Some(None);
        }
        let params = self.hot.shaft_params.as_ref().and_then(|o| o.clone());
        let Some(params) = params else {
            return;
        };
        let reduction = self.hot.reduction.as_ref().and_then(|o| o.as_ref());
        let discs = self.discover_shaft_sites(reduction);
        self.hot.shaft_beds = discs.iter().map(|d| d.bed).collect();
        for d in &discs {
            self.hot.members.insert(d.piece_id);
            self.hot.members.insert(d.bed);
        }
        let Some(densities) = self.items.densities.as_ref() else {
            return;
        };
        let table = densities.materials().clone();
        self.hot
            .shaft_entries
            .retain(|e| discs.iter().any(|d| d.key() == e.key()));
        let mut drop_keys: Vec<(EntityId, EntityId, EntityId)> = Vec::new();
        for d in &discs {
            match self
                .hot
                .shaft_entries
                .iter()
                .position(|e| e.key() == d.key())
            {
                Some(i) => {
                    if self.hot.shaft_entries[i].stale(d) {
                        match build_shaft_site(d, densities, &table, reduction, &params) {
                            Some((site, snapshot)) => {
                                self.hot.shaft_entries[i].site = site;
                                self.hot.shaft_entries[i].snapshot = snapshot;
                                self.hot.shaft_entries[i].bed_row = d.bed_row.clone();
                            }
                            None => drop_keys.push(self.hot.shaft_entries[i].key()),
                        }
                    }
                }
                None => {
                    if let Some((site, snapshot)) =
                        build_shaft_site(d, densities, &table, reduction, &params)
                    {
                        self.hot.shaft_entries.push(ShaftEntry {
                            piece: d.piece_id,
                            solid: d.solid,
                            bed: d.bed,
                            bed_row: d.bed_row.clone(),
                            site,
                            snapshot,
                        });
                    }
                }
            }
        }
        if !drop_keys.is_empty() {
            self.hot
                .shaft_entries
                .retain(|e| !drop_keys.contains(&e.key()));
        }
        struct Done {
            piece: EntityId,
            bed: EntityId,
            inside: Vec<Bulk>,
            bed_mass: f64,
            bed_temp: f64,
            bed_row: String,
        }
        let mut done: Vec<Done> = Vec::new();
        for e in &mut self.hot.shaft_entries {
            let out = e.site.step(dt, &table);
            if !out.asleep {
                e.snapshot = e.site.written_bulks();
                done.push(Done {
                    piece: e.piece,
                    bed: e.bed,
                    inside: e.snapshot.clone(),
                    bed_mass: e.site.bed_mass_kg(),
                    bed_temp: e.site.bed_temperature_k(),
                    bed_row: e.bed_row.clone(),
                });
            }
        }
        for w in done {
            if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&w.piece) {
                *inside = w.inside.iter().cloned().map(Item::Bulk).collect();
            }
            if let Some(i) = self.index(w.piece) {
                let mass = self.items.bodies[&w.piece].mass();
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
            if let Some(i) = self.index(w.bed) {
                let mass = self.items.bodies[&w.bed].mass();
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
            }
        }
    }
}

/// Builds a shaft site from discovered matter (the S2 build's twin:
/// bed lumps and wall link measured the same way). Returns the site
/// and the written-bulk snapshot it starts from. `None` when the
/// matter cannot form a site (data gaps refuse, never default).
pub(super) fn build_shaft_site(
    d: &ShaftDiscovered,
    densities: &creeer_sim::items::kit::Densities,
    _table: &creeer_materials::MaterialTable,
    reduction: Option<&ReductionTable>,
    params: &ShaftParams,
) -> Option<(ShaftSite, Vec<Bulk>)> {
    let reduction = reduction?;
    let bed_row = densities.material(&d.bed_row)?;
    let reaction = bed_row.reaction.clone()?;
    // R5: loud refusal (validated at params load; this is the
    // belt-and-braces check at the build that consumes the row).
    densities
        .material(&params.slag_row)
        .expect("slag row validated at params load")
        .melting
        .expect("slag row carries a melting interval (validated at params load)");
    let Form::Block { size } = d.piece.form else {
        return None;
    };
    if !(bed_row.emissivity > 0.0 && d.bed_bulk.temperature.is_finite()) {
        return None;
    }
    let wall_thick = 2.0 * d.piece.wall;
    let inner = size - DVec3::splat(wall_thick);
    if inner.min_element() <= 0.0 {
        return None;
    }
    let cross_section_m2 = inner.x * inner.y;
    let exposed = d.top_area_m2 - size.x * size.y;
    if exposed <= 0.0 || exposed.is_nan() || cross_section_m2 <= 0.0 {
        return None;
    }
    let built = bed_lumps(&d.bed_bulk, bed_row, exposed)?;
    let solid_row = densities.material(&d.solid_row)?;
    let wall =
        solid_row.conductivity.at(d.bed_bulk.temperature) * d.surface_area_m2 / d.thickness_m;
    if !wall.is_finite() || wall < 0.0 {
        return None;
    }
    // Node/accumulator split (the stated convention).
    let (nodes, accumulators) = if d.inside_bulks.len() >= 5 {
        let n = d.inside_bulks.len();
        (
            d.inside_bulks[..n - 3].to_vec(),
            (
                d.inside_bulks[n - 3].clone(),
                d.inside_bulks[n - 2].clone(),
                d.inside_bulks[n - 1].clone(),
            ),
        )
    } else {
        (
            d.inside_bulks.clone(),
            (empty_bulk(), empty_bulk(), empty_bulk()),
        )
    };
    if nodes.is_empty() {
        return None;
    }
    let cfg = HearthConfig {
        volume_m3: d.solid_volume_m3,
        ambient_k: 293.15,
        pressure_pa: 101_325.0,
        oxygen_mole_fraction: 0.21,
        bed_cross_section_m2: d.top_area_m2,
        wall_conductance_w_per_k: wall,
    };
    let hearth =
        Hearth::new(cfg, built.lumps, reaction, bed_row.emissivity).with_layer_count(nodes.len());
    let snapshot = {
        let mut v = nodes.clone();
        v.push(accumulators.0.clone());
        v.push(accumulators.1.clone());
        v.push(accumulators.2.clone());
        v
    };
    let setup = ShaftSetup {
        params: params.clone(),
        airflow_m3_s: 0.0,
        cross_section_m2,
        emissivity: bed_row.emissivity,
        bed_material: bed_row.clone(),
        lump_kg: built.per_lump_kg,
        lump_radius_m: built.radius_m,
        lump_radiation_area_m2: built.radiation_area_m2,
    };
    let site = ShaftSite::new(hearth, nodes, accumulators, setup).with_reduction(reduction.clone());
    Some((site, snapshot))
}
