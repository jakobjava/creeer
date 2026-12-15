//! Bloomery shaft site (G3.2 S4, ADR-0056 addendum): a vertical
//! stack of node inventories (index 0 = top) over one stratified
//! hearth parcel, stepped at the hot-site 10 Hz. Solids descend by
//! plug flow at the pack descent rate (whole-bulk pro-rata splits
//! between node inventories, stated approximation); the bottom
//! node's outflow routes by constituent — reduction metals to the
//! bloom bulk (with entrained slag), formation solids to the slag
//! pool, everything else to the furnace-bottom residue. The slag
//! pool's phase reads its material row's melting interval at its
//! own temperature; the bloom's porosity rides as a bulk-density
//! deficit (pack value). Formation/reduction gas books per node
//! live in `hot_site_shaft_reduce.rs`; discovery and write-back in
//! `hot_site_shaft_discover.rs`. No zone is named anywhere: the
//! four node inventories against four gas layers are the whole
//! geometry (research 1.4.1 binding).

use super::hot_site::SLEEP_K;
use super::hot_site_data::{ReductionTable, Row};
use super::hot_site_shaft_data::ShaftParams;
use super::hot_site_shaft_reduce::{ConvertOutcome, kg_of};
use creeer_materials::Material;
use creeer_materials::MaterialTable;
use creeer_materials::species::Phase;
use creeer_sim::hearth::Hearth;
use creeer_sim::items::Bulk;
use std::sync::Arc;

/// Cumulative shaft books (mol / kg) and the last step's converts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaftBook {
    pub reduced_mol: f64,
    pub calcined_mol: f64,
    pub formed_mol: f64,
    /// Charcoal carbon fed from the bottom node into bed lumps (kg).
    pub fed_kg: f64,
    /// `Particle::convert` calls in the last step (all nodes).
    pub converts_last_step: usize,
}

/// One shaft step's outcome (test-facing books).
#[derive(Clone, Debug, PartialEq)]
pub struct ShaftOutput {
    pub asleep: bool,
    pub bed_temperature_k: f64,
    /// Radiation+convection exchange into all nodes (J, signed).
    pub exchange_j: f64,
    pub reduced_mol: f64,
    pub formed_mol: f64,
    /// Metallic bloom constituent now in the bloom bulk (kg).
    pub bloom_metal_kg: f64,
    /// Slag constituent now in the slag pool (kg).
    pub slag_kg: f64,
}

/// Stated construction inputs beyond the hearth parcel and nodes.
pub(super) struct ShaftSetup {
    pub(super) params: ShaftParams,
    pub(super) airflow_m3_s: f64,
    /// Node exchange area (m2): the shaft bore cross-section.
    pub(super) cross_section_m2: f64,
    /// Bed material emissivity for the node exchange.
    pub(super) emissivity: f64,
    /// Bed material row (fresh feed lumps are born as this row).
    pub(super) bed_material: Material,
    /// Feed lump discretisation (the bed build's per-lump numbers).
    pub(super) lump_kg: f64,
    pub(super) lump_radius_m: f64,
    pub(super) lump_radiation_area_m2: f64,
}

/// An empty accumulator bulk (the bloom/slag/residue zero state).
pub(super) fn empty_bulk() -> Bulk {
    Bulk {
        mass: 0.0,
        composition: Vec::new(),
        temperature: 293.15,
        specific_heat: 1000.0,
        grain: 0.0,
        bulk_density: 1000.0,
        phase_fraction_solid: 1.0,
    }
}

/// One bloomery shaft site: hearth parcel + node inventories +
/// product accumulators. Nodes are index 0 = top.
#[derive(Debug)]
pub struct ShaftSite {
    pub(super) hearth: Hearth,
    pub(super) nodes: Vec<Bulk>,
    pub(super) bloom: Bulk,
    pub(super) slag: Bulk,
    pub(super) residue: Bulk,
    pub(super) reduction: Option<Arc<ReductionTable>>,
    pub(super) book: ShaftBook,
    pub(super) params: ShaftParams,
    pub(super) airflow_m3_s: f64,
    pub(super) cross_section_m2: f64,
    pub(super) emissivity: f64,
    pub(super) bed_material: Material,
    pub(super) lump_kg: f64,
    pub(super) lump_radius_m: f64,
    pub(super) lump_radiation_area_m2: f64,
    pub(super) feed_buffer_kg: f64,
    pub(super) feed_constituent: Option<String>,
    pub(super) bloom_metals: Vec<String>,
    pub(super) formation_solids: Vec<String>,
}

impl ShaftSite {
    /// A shaft of `nodes` (top first) over `hearth`, with the three
    /// product accumulators (bloom, slag, residue) as discovered.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        hearth: Hearth,
        nodes: Vec<Bulk>,
        accumulators: (Bulk, Bulk, Bulk),
        setup: ShaftSetup,
    ) -> Self {
        assert!(
            !nodes.is_empty()
                && setup.cross_section_m2 > 0.0
                && setup.airflow_m3_s >= 0.0
                && setup.airflow_m3_s.is_finite()
                && setup.lump_kg > 0.0
                && setup.lump_radius_m > 0.0
                && (0.0..=1.0).contains(&setup.emissivity),
            "a shaft site needs nodes, a bore area, an airflow and feed numbers"
        );
        assert!(
            setup.params.descent_kg_s > 0.0
                && setup.params.descent_kg_s.is_finite()
                && (0.0..0.9).contains(&setup.params.bloom_porosity)
                && !setup.params.slag_row.is_empty(),
            "shaft parameters must be in range (validated at pack load)"
        );
        let (bloom, slag, residue) = accumulators;
        Self {
            hearth,
            nodes,
            bloom,
            slag,
            residue,
            reduction: None,
            book: ShaftBook::default(),
            params: setup.params,
            airflow_m3_s: setup.airflow_m3_s,
            cross_section_m2: setup.cross_section_m2,
            emissivity: setup.emissivity,
            bed_material: setup.bed_material,
            lump_kg: setup.lump_kg,
            lump_radius_m: setup.lump_radius_m,
            lump_radiation_area_m2: setup.lump_radiation_area_m2,
            feed_buffer_kg: 0.0,
            feed_constituent: None,
            bloom_metals: Vec::new(),
            formation_solids: Vec::new(),
        }
    }

    /// Attaches the reduction pack table and derives the routing
    /// sets (bloom metals, formation solids, feed constituent) from
    /// its rows — data, never per-ore code.
    pub fn with_reduction(mut self, table: ReductionTable) -> Self {
        for row in table.rows() {
            match row {
                Row::Reduction { metal, donor, .. } => {
                    if !self.bloom_metals.contains(metal) {
                        self.bloom_metals.push(metal.clone());
                    }
                    if self.feed_constituent.is_none() {
                        self.feed_constituent = Some(donor.clone());
                    }
                }
                Row::Formation { products, .. } => {
                    for (name, _) in products {
                        let is_gas = table.species(name).is_some_and(|sp| sp.phase == Phase::Gas);
                        if !is_gas && !self.formation_solids.contains(name) {
                            self.formation_solids.push(name.clone());
                        }
                    }
                }
                Row::Calcination { .. } => {}
            }
        }
        self.reduction = Some(Arc::new(table));
        self
    }

    /// Restates the airflow (the bellows seam, mirror of
    /// `HotSite::set_airflow_m3_s`: no production caller until an
    /// air mover is discovered; rigs/tests drive it here).
    #[allow(dead_code)]
    pub fn set_airflow_m3_s(&mut self, airflow_m3_s: f64) {
        assert!(
            airflow_m3_s >= 0.0 && airflow_m3_s.is_finite(),
            "airflow is a nonnegative volume rate"
        );
        self.airflow_m3_s = airflow_m3_s;
    }

    /// Node inventories (top first).
    #[allow(dead_code)] // test-facing, the S3 rig precedent
    pub fn nodes(&self) -> &[Bulk] {
        &self.nodes
    }

    /// The bloom accumulator bulk.
    #[allow(dead_code)] // test-facing, the S3 rig precedent
    pub fn bloom_bulk(&self) -> &Bulk {
        &self.bloom
    }

    /// The slag pool bulk.
    #[allow(dead_code)] // test-facing, the S3 rig precedent
    pub fn slag_bulk(&self) -> &Bulk {
        &self.slag
    }

    /// The furnace-bottom residue bulk.
    #[allow(dead_code)] // test-facing, the S3 rig precedent
    pub fn residue_bulk(&self) -> &Bulk {
        &self.residue
    }

    /// The bulks as written back into the shaft piece: nodes top
    /// first, then bloom, slag, residue (the stated convention).
    pub fn written_bulks(&self) -> Vec<Bulk> {
        let mut out = self.nodes.clone();
        out.push(self.bloom.clone());
        out.push(self.slag.clone());
        out.push(self.residue.clone());
        out
    }

    /// Mean bed temperature now (K).
    pub fn bed_temperature_k(&self) -> f64 {
        self.hearth.bed_temperature_k()
    }

    /// Bed mass now (kg): the lumps' total.
    pub fn bed_mass_kg(&self) -> f64 {
        self.hearth.lumps.iter().map(|h| h.lump.mass_kg()).sum()
    }

    /// The cumulative books.
    #[allow(dead_code)] // test-facing, the S3 rig precedent
    pub fn book(&self) -> &ShaftBook {
        &self.book
    }

    /// Metallic bloom constituent in the bloom bulk (kg).
    fn bloom_metal_kg(&self) -> f64 {
        self.bloom_metals
            .iter()
            .map(|m| kg_of(&self.bloom, m))
            .sum()
    }

    fn output(&self, asleep: bool, exchange_j: f64, outcome: &ConvertOutcome) -> ShaftOutput {
        ShaftOutput {
            asleep,
            bed_temperature_k: self.hearth.bed_temperature_k(),
            exchange_j,
            reduced_mol: outcome.reduced_mol,
            formed_mol: outcome.formed_mol,
            bloom_metal_kg: self.bloom_metal_kg(),
            slag_kg: kg_of(&self.slag, &self.params.slag_row),
        }
    }

    /// Steps the shaft `dt` seconds. Order (operator split,
    /// stated): (1) hearth parcel; (2) node radiation exchange
    /// against layer lump temperatures (the S2 intercepted book);
    /// (3) per-node conversion; (4) bed
    /// feeding from the bottom node's donor carbon; (5) plug-flow
    /// descent and outflow routing; (6) slag phase readback.
    pub fn step(&mut self, dt: f64, table: &MaterialTable) -> ShaftOutput {
        assert!(dt > 0.0 && dt.is_finite(), "a shaft step needs a duration");
        let bed0 = self.hearth.bed_temperature_k();
        let cold = bed0 < SLEEP_K
            && self.nodes.iter().all(|n| n.temperature < SLEEP_K)
            && self.slag.temperature < SLEEP_K;
        if cold {
            return self.output(true, 0.0, &ConvertOutcome::default());
        }
        let out = self.hearth.step(dt, self.airflow_m3_s);
        let exchange_j = self.exchange_nodes(dt, out.radiation_j, out.air_in_mol / dt);
        let mut total = ConvertOutcome::default();
        for i in 0..self.nodes.len() {
            let o = self.convert_node(i, dt, table);
            total.calcined_mol += o.calcined_mol;
            total.reduced_mol += o.reduced_mol;
            total.formed_mol += o.formed_mol;
            total.reaction_heat_j += o.reaction_heat_j;
            total.converts += o.converts;
        }
        self.book.calcined_mol += total.calcined_mol;
        self.book.reduced_mol += total.reduced_mol;
        self.book.formed_mol += total.formed_mol;
        self.book.converts_last_step = total.converts;
        let bottom_temp = self.nodes[self.nodes.len() - 1].temperature;
        self.feed_bed(&out, bottom_temp);
        self.descend(dt, table);
        self.refresh_slag_phase(table);
        self.output(false, exchange_j, &total)
    }
}

#[cfg(test)]
#[path = "hot_site_shaft_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "hot_site_shaft_tests2.rs"]
mod tests2;
#[cfg(test)]
#[path = "hot_site_shaft_tests3.rs"]
mod tests3;
#[cfg(test)]
#[path = "hot_site_shaft_tests4.rs"]
mod tests4;
