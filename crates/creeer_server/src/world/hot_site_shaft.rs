//! Bloomery shaft site (G3.2 S4, ADR-0056 addendum): node
//! inventories (index 0 = top) over one stratified hearth parcel
//! at 10 Hz. Solids descend by plug flow at the pack rate; the
//! bottom outflow routes by constituent (metals to the bloom
//! bulk with entrained slag, formation solids to the slag pool,
//! the rest to residue). Slag phase reads its row's melting
//! interval; bloom porosity rides as a density deficit. Gas
//! books per node live in `hot_site_shaft_reduce.rs`; discovery
//! and write-back in `hot_site_shaft_discover.rs`. No zone is
//! named anywhere (research 1.4.1 binding).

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
    pub fed_kg: f64,               // donor fed from bottom node into bed lumps (kg)
    pub converts_last_step: usize, // Particle::convert calls last step
}

/// One shaft step's outcome (test-facing books).
#[derive(Clone, Debug, PartialEq)]
pub struct ShaftOutput {
    pub asleep: bool,
    pub bed_temperature_k: f64,
    pub exchange_j: f64, // radiation+convection into all nodes (J, signed)
    pub reduced_mol: f64,
    pub formed_mol: f64,
    pub exhaust_carbon_mol: f64,
    pub exhaust_oxygen_mol: f64,
    pub air_in_mol: f64,
    pub oxidised_carbon_mol: f64,
    pub gasified_carbon_mol: f64,
    pub bloom_metal_kg: f64, // metallic bloom constituent now (kg)
    pub slag_kg: f64,        // slag constituent now in the pool (kg)
}

/// Stated construction inputs beyond the hearth parcel and nodes.
pub(super) struct ShaftSetup {
    pub(super) params: ShaftParams,
    pub(super) airflow_m3_s: f64,
    pub(super) cross_section_m2: f64,  // shaft bore area (m2)
    pub(super) emissivity: f64,        // bed row emissivity (node exchange)
    pub(super) bed_material: Material, // feed lumps are born as this row
    // Feed lump discretisation (the bed build's per-lump numbers).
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

/// One shaft site: hearth parcel + node inventories (0 = top).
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
    // Donor carbon fraction + kg/mol donor carbon, derived at
    // attach from the donor species row (R4; unnamed = pure C).
    pub(super) feed_carbon_frac: f64,
    pub(super) feed_carbon_kgmol: f64,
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
            feed_carbon_frac: 1.0,
            feed_carbon_kgmol: creeer_materials::elements::atomic_weight(6) * 1e-3,
            bloom_metals: Vec::new(),
            formation_solids: Vec::new(),
        }
    }

    /// Attaches the table; derives routing sets + the single feed
    /// donor (R4 refusal before any mutation).
    pub fn with_reduction(mut self, table: ReductionTable) -> Self {
        // Donor honesty (R4): one feed donor per pack, else refuse
        // loud before mutation (never silently feed the first).
        let mut donors: Vec<String> = Vec::new();
        for row in table.rows() {
            let donor = match row {
                Row::Reduction { donor, .. } | Row::Formation { donor, .. } => donor,
                Row::Calcination { .. } => continue,
            };
            if !donors.contains(donor) {
                donors.push(donor.clone());
            }
        }
        assert!(
            donors.len() <= 1,
            "shaft feeding supports one donor constituent per pack, found              {donors:?}: refusing to feed silently from the first donor"
        );
        if let Some(donor) = donors.first() {
            let (frac, kgmol) = donor_carbon_stoich(&table, donor);
            self.feed_constituent = Some(donor.clone());
            self.feed_carbon_frac = frac;
            self.feed_carbon_kgmol = kgmol;
        } else {
            self.feed_constituent = None;
        }
        for row in table.rows() {
            match row {
                Row::Reduction {
                    metal, donor: _, ..
                } => {
                    if !self.bloom_metals.contains(metal) {
                        self.bloom_metals.push(metal.clone());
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

    /// Restates airflow (the bellows seam, mirror of
    /// `HotSite::set_airflow_m3_s`; rigs/tests drive it here).
    #[allow(dead_code)]
    pub fn set_airflow_m3_s(&mut self, airflow_m3_s: f64) {
        assert!(
            airflow_m3_s >= 0.0 && airflow_m3_s.is_finite(),
            "airflow is a nonnegative volume rate"
        );
        self.airflow_m3_s = airflow_m3_s;
    }

    #[allow(dead_code)] // test-facing
    pub fn nodes(&self) -> &[Bulk] {
        &self.nodes
    }

    #[allow(dead_code)] // test-facing
    pub fn bloom_bulk(&self) -> &Bulk {
        &self.bloom
    }

    #[allow(dead_code)] // test-facing
    pub fn slag_bulk(&self) -> &Bulk {
        &self.slag
    }

    #[allow(dead_code)] // test-facing
    pub fn residue_bulk(&self) -> &Bulk {
        &self.residue
    }

    /// Written-back bulks: nodes top-first, then bloom, slag, residue.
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
        // Lumps plus the hearth ash sink (retired ash stays in the bed pile).
        self.hearth
            .lumps
            .iter()
            .map(|h| h.lump.mass_kg())
            .sum::<f64>()
            + self.hearth.ash_kg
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

    fn output(
        &self,
        asleep: bool,
        exchange_j: f64,
        outcome: &ConvertOutcome,
        books: Option<&creeer_sim::hearth::HearthOutput>,
    ) -> ShaftOutput {
        ShaftOutput {
            asleep,
            bed_temperature_k: self.hearth.bed_temperature_k(),
            exchange_j,
            reduced_mol: outcome.reduced_mol,
            formed_mol: outcome.formed_mol,
            exhaust_carbon_mol: books.map_or(0.0, |b| b.exhaust_carbon_mol),
            exhaust_oxygen_mol: books.map_or(0.0, |b| b.exhaust_oxygen_mol),
            air_in_mol: books.map_or(0.0, |b| b.air_in_mol),
            oxidised_carbon_mol: books.map_or(0.0, |b| b.oxidised_carbon_mol),
            gasified_carbon_mol: books.map_or(0.0, |b| b.gasified_carbon_mol),
            bloom_metal_kg: self.bloom_metal_kg(),
            slag_kg: kg_of(&self.slag, &self.params.slag_row),
        }
    }

    /// Steps `dt` seconds (operator-split order in the module docs'
    /// sibling files): hearth, exchange, conversion, feeding,
    /// descent, slag phase readback.
    pub fn step(&mut self, dt: f64, table: &MaterialTable) -> ShaftOutput {
        assert!(dt > 0.0 && dt.is_finite(), "a shaft step needs a duration");
        let bed0 = self.hearth.bed_temperature_k();
        let cold = bed0 < SLEEP_K
            && self.nodes.iter().all(|n| n.temperature < SLEEP_K)
            && self.slag.temperature < SLEEP_K;
        if cold {
            return self.output(true, 0.0, &ConvertOutcome::default(), None);
        }
        let out = self.hearth.step(dt, self.airflow_m3_s);
        let exchange_j = self.exchange_nodes(dt, out.radiation_j);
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
        self.output(false, exchange_j, &total, Some(&out))
    }
}

/// Donor carbon stoichiometry from its pack species row (R4):
/// the donor element is the one element shared with the row's
/// oxidised gas (else refuse loud); unnamed donors book as pure
/// carbon (the S3 convention). Returns (fraction, kg per mol).
fn donor_carbon_stoich(table: &ReductionTable, donor: &str) -> (f64, f64) {
    let Some(sp) = table.species(donor) else {
        return (1.0, creeer_materials::elements::atomic_weight(6) * 1e-3);
    };
    let mut ox_atoms: Vec<u8> = Vec::new(); // oxidised gas of the first row naming this donor
    for row in table.rows() {
        let (row_donor, oxidised) = match row {
            Row::Reduction {
                donor: d, oxidised, ..
            }
            | Row::Formation {
                donor: d, oxidised, ..
            } => (d, oxidised),
            Row::Calcination { .. } => continue,
        };
        if row_donor == donor {
            ox_atoms = table
                .species(oxidised)
                .expect("checked at load")
                .formula
                .atoms
                .keys()
                .copied()
                .collect();
            break;
        }
    }
    let shared: Vec<u8> = sp
        .formula
        .atoms
        .keys()
        .copied()
        .filter(|z| ox_atoms.contains(z))
        .collect();
    assert!(
        shared.len() == 1,
        "shaft donor {donor:?}: expected exactly one element shared with          its oxidised gas, found {shared:?} — refusing ambiguous feeding"
    );
    let z = shared[0];
    let atoms = sp.formula.atoms[&z];
    let kgmol = creeer_materials::elements::atomic_weight(z) * 1e-3;
    let frac = atoms * kgmol / sp.molar_mass;
    assert!(
        frac > 0.0 && frac <= 1.0 && frac.is_finite(),
        "shaft donor {donor:?}: carbon fraction {frac} out of range"
    );
    (frac, kgmol)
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
