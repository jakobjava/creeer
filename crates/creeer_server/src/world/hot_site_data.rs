//! Crucible reduction pack data (G3.2 S3, ADR-0056 addendum): the
//! per-species rows of `data/hearth.ron`, keyed by the species name in a
//! charge bulk's composition. This is the one place the hot site reads
//! reaction parameters (LAWS 2 — a new ore is a new row, never new
//! code): particle density, gas-film coefficient, product-layer
//! diffusivity and the Arrhenius surface term of the shrinking-core
//! law, plus the stoichiometry each reaction books by. Species
//! thermodynamics (Gibbs/enthalpy/heat capacity, molar masses) stay in
//! the species table; this table only resolves and validates names
//! against it and against the material rows the metal products pool
//! into. Loaded once per world (the registry caches it, like
//! `Densities`); rows carry no tick-path cost beyond a name lookup.

use super::hot_site_data_def::RowDef;
use creeer_data::Data;
use creeer_data::merge::{Step, ron_list};
use creeer_materials::MaterialTable;
use creeer_materials::species::{R, Species, SpeciesTable};
use std::sync::Arc;

/// One transform a charge species undergoes in the crucible.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    /// Decomposition to named products (malachite calcination): each
    /// mole of reactant makes `products` moles of each named species.
    Calcination {
        species: String,
        density: f64,
        film: f64,
        diffusivity: f64,
        surface_a: f64,
        activation: f64,
        products: Vec<(String, f64)>,
    },
    /// Gas reduction to a metal pool (CuO + CO, SnO2 + 2CO): each mole
    /// of oxide makes `metal_atoms` moles of the `metal` material row's
    /// element, consuming `co_per_mol` moles of the `reductant` gas
    /// through the crucible gas cycle and `carbon_per_mol` moles of
    /// the `donor` charge constituent net, exporting the `oxidised`
    /// gas (ADR-0056 S3 addendum for the cycle book). The gas and
    /// donor names are row data; only the shipped hearth `System`
    /// subset lookup by those names is API-forced.
    Reduction {
        species: String,
        density: f64,
        film: f64,
        diffusivity: f64,
        surface_a: f64,
        activation: f64,
        metal: String,
        metal_species: String,
        metal_atoms: f64,
        co_per_mol: f64,
        carbon_per_mol: f64,
        reductant: String,
        oxidised: String,
        donor: String,
    },
    /// Compound formation in a melt (slag: silica + iron oxide ->
    /// fayalite): each mole of reactant consumes `partner_per_mol`
    /// moles of the `partner` solid and `co_per_mol` moles of the
    /// `reductant` gas through the same cycle book as `Reduction`
    /// (donor carbon regenerating reductant, net oxidised export),
    /// making `products` (solids accumulate; gas products book gross
    /// into the working layer). `min_temp_k` gates the pass: below it
    /// no melt exists for the reaction to run in (0 = ungated).
    Formation {
        species: String,
        density: f64,
        film: f64,
        diffusivity: f64,
        surface_a: f64,
        activation: f64,
        partner: String,
        partner_per_mol: f64,
        products: Vec<(String, f64)>,
        co_per_mol: f64,
        carbon_per_mol: f64,
        reductant: String,
        oxidised: String,
        donor: String,
        min_temp_k: f64,
    },
}

impl Row {
    /// The reactant species this row acts on (the composition key).
    pub(super) fn species(&self) -> &str {
        match self {
            Row::Calcination { species, .. }
            | Row::Reduction { species, .. }
            | Row::Formation { species, .. } => species,
        }
    }

    /// Crystal density (kg/m3), film (m/s), product-layer diffusivity
    /// (m2/s) and the Arrhenius surface term (a in m/s, E in J/mol).
    pub(super) fn particle(&self) -> (f64, f64, f64, f64, f64) {
        match self {
            Row::Calcination {
                density,
                film,
                diffusivity,
                surface_a,
                activation,
                ..
            }
            | Row::Reduction {
                density,
                film,
                diffusivity,
                surface_a,
                activation,
                ..
            }
            | Row::Formation {
                density,
                film,
                diffusivity,
                surface_a,
                activation,
                ..
            } => (*density, *film, *diffusivity, *surface_a, *activation),
        }
    }

    /// Surface-reaction velocity (m/s) at `temp_k`: a * exp(-E/(R T)).
    pub(super) fn surface_at(&self, temp_k: f64) -> f64 {
        let (_, _, _, a, activation) = self.particle();
        let exponent = (-activation / (R * temp_k)).clamp(-700.0, 700.0);
        a * creeer_math::det::exp(exponent)
    }
}

/// The merged reduction rows of every pack (table `hearth`, file
/// `hearth.ron`), with the species table they resolve against.
#[derive(Clone, Debug)]
pub(super) struct ReductionTable {
    rows: Vec<Row>,
    species: Arc<SpeciesTable>,
}

impl ReductionTable {
    /// Parses one pack file's rows against the shipped species table.
    /// Test-facing (the made-up-material arm); the allowance at each
    /// item below marks that deliberate test-only surface.
    ///
    /// # Errors
    /// If a row does not parse, a species it names is unknown, or a
    /// species repeats.
    #[allow(dead_code)]
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let defs: Vec<RowDef> = ron_list(text).map_err(|e| format!("hearth: {e}"))?;
        Self::from_defs(defs, SpeciesTable::reference())
    }

    /// The rows of every pack of `data` (table `hearth`, `hearth.ron`):
    /// later packs replace a species row of the same name; a manifest
    /// removes one by its species name. Species resolve against the
    /// packs' own species table.
    ///
    /// # Errors
    /// As [`Self::parse`], or if a file does not parse.
    #[allow(dead_code)] // test-facing; production builds via from_data_with_species
    pub(super) fn from_data(data: &Data, materials: &MaterialTable) -> Result<Self, String> {
        Self::from_data_with_species(data, SpeciesTable::from_data(data)?, materials)
    }

    /// As [`Self::from_data`], resolving species against an already
    /// built species table (world construction reuses the startup
    /// table — the tick path never re-parses the species pack,
    /// fix round 1 B1).
    ///
    /// # Errors
    /// As [`Self::from_data`].
    pub(super) fn from_data_with_species(
        data: &Data,
        species: SpeciesTable,
        materials: &MaterialTable,
    ) -> Result<Self, String> {
        let mut rows: Vec<Row> = Vec::new();
        for step in &data.table("hearth", "hearth.ron").steps {
            match step {
                Step::File { pack, path, text } => {
                    let origin = format!("{pack}: {path}");
                    let defs: Vec<RowDef> = ron_list(text).map_err(|e| format!("{origin}: {e}"))?;
                    for def in defs {
                        let row = def.build().map_err(|e| format!("{origin}: {e}"))?;
                        if let Some(old) = rows.iter_mut().find(|r| r.species() == row.species()) {
                            *old = row;
                        } else {
                            rows.push(row);
                        }
                    }
                }
                Step::Remove { names, .. } => {
                    rows.retain(|r| !names.iter().any(|n| n == r.species()));
                }
            }
        }
        let table = Self {
            rows,
            species: Arc::new(species),
        };
        table.check_species()?;
        table.validate(materials)?;
        Ok(table)
    }

    #[allow(dead_code)] // only via `parse`, above
    fn from_defs(defs: Vec<RowDef>, species: SpeciesTable) -> Result<Self, String> {
        let mut rows = Vec::new();
        for def in defs {
            let row = def.build()?;
            if rows.iter().any(|r: &Row| r.species() == row.species()) {
                return Err(format!("hearth: species {} defined twice", row.species()));
            }
            rows.push(row);
        }
        let table = Self {
            rows,
            species: Arc::new(species),
        };
        table.check_species()?;
        Ok(table)
    }

    /// Every named species (reactants, products, metals) must exist.
    fn check_species(&self) -> Result<(), String> {
        for row in &self.rows {
            let mut names: Vec<&str> = vec![row.species()];
            match row {
                Row::Calcination { products, .. } => {
                    names.extend(products.iter().map(|(n, _)| n.as_str()));
                }
                Row::Reduction {
                    metal_species,
                    reductant,
                    oxidised,
                    ..
                } => names.extend([metal_species.as_str(), reductant, oxidised]),
                Row::Formation {
                    partner,
                    products,
                    reductant,
                    oxidised,
                    ..
                } => {
                    names.push(partner.as_str());
                    names.extend(products.iter().map(|(n, _)| n.as_str()));
                    names.extend([reductant.as_str(), oxidised.as_str()]);
                }
            }
            for name in names {
                if self.species.get(name).is_none() {
                    return Err(format!("hearth: unknown species {name:?}"));
                }
            }
        }
        Ok(())
    }

    /// Cross-checks against the material rows: each reduction's metal
    /// is a material row, its metal atoms match the reactant formula
    /// and the metal species, and calcination products balance the
    /// reactant atom for atom (the stoichiometry the step books by).
    ///
    /// # Errors
    /// On the first row that disagrees.
    pub(super) fn validate(&self, materials: &MaterialTable) -> Result<(), String> {
        for row in &self.rows {
            match row {
                Row::Calcination {
                    species, products, ..
                } => {
                    let reactant = self.species.get(species).expect("checked at load");
                    let mut balance = reactant.formula.atoms.clone();
                    for (name, nu) in products {
                        let product = self.species.get(name).expect("checked at load");
                        for (z, n) in &product.formula.atoms {
                            *balance.entry(*z).or_insert(0.0) -= nu * n;
                        }
                    }
                    if balance.values().any(|v| v.abs() > 1e-9) {
                        return Err(format!(
                            "hearth {species}: products do not balance the reactant"
                        ));
                    }
                }
                Row::Reduction {
                    species,
                    metal,
                    metal_species,
                    metal_atoms,
                    ..
                } => {
                    if materials.get(metal).is_none() {
                        return Err(format!("hearth {species}: metal row {metal:?} missing"));
                    }
                    let reactant = self.species.get(species).expect("checked at load");
                    let metal_sp = self.species.get(metal_species).expect("checked at load");
                    // The metal element is the metal species' one element;
                    // both formulas must carry it `metal_atoms` times.
                    let mut only = metal_sp.formula.atoms.iter();
                    let Some((&z, &per_metal)) = only.next() else {
                        return Err(format!("hearth {species}: metal species is empty"));
                    };
                    if only.next().is_some() || (per_metal - 1.0).abs() > 1e-9 {
                        return Err(format!(
                            "hearth {species}: metal species must be one atom of one element"
                        ));
                    }
                    let in_reactant = reactant.formula.atoms.get(&z).copied().unwrap_or(0.0);
                    if (in_reactant - metal_atoms).abs() > 1e-9 {
                        return Err(format!(
                            "hearth {species}: metal_atoms {metal_atoms} disagrees with \
                             the reactant formula ({in_reactant})"
                        ));
                    }
                }
                Row::Formation {
                    species,
                    partner,
                    partner_per_mol,
                    products,
                    co_per_mol,
                    reductant,
                    oxidised,
                    ..
                } => {
                    // Gross balance the step books by: reactant +
                    // partner + co*reductant == products + co*oxidised,
                    // atom for atom (the cycle's net book is the
                    // reactant-side abstraction, as in Reduction).
                    let reactant = self.species.get(species).expect("checked at load");
                    let mut balance = reactant.formula.atoms.clone();
                    let add = |balance: &mut std::collections::BTreeMap<u8, f64>,
                               sp: &Species,
                               nu: f64| {
                        for (z, n) in &sp.formula.atoms {
                            *balance.entry(*z).or_insert(0.0) += nu * n;
                        }
                    };
                    let partner_sp = self.species.get(partner).expect("checked at load");
                    add(&mut balance, partner_sp, *partner_per_mol);
                    let red_sp = self.species.get(reductant).expect("checked at load");
                    add(&mut balance, red_sp, *co_per_mol);
                    for (name, nu) in products {
                        let product = self.species.get(name).expect("checked at load");
                        add(&mut balance, product, -*nu);
                    }
                    let ox_sp = self.species.get(oxidised).expect("checked at load");
                    add(&mut balance, ox_sp, -*co_per_mol);
                    if balance.values().any(|v| v.abs() > 1e-9) {
                        return Err(format!(
                            "hearth {species}: formation products do not balance the \
                             reactant + partner + reductant"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// The row acting on `species`, if the packs state one.
    pub(super) fn row(&self, species: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.species() == species)
    }

    /// Every row, in pack order.
    pub(super) fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Row count (the validation tests pin the shipped set).
    #[allow(dead_code)]
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    /// A row's crystal density (kg/m3) by species name.
    #[allow(dead_code)]
    pub(super) fn density_of(&self, species: &str) -> Option<f64> {
        self.row(species).map(|r| r.particle().0)
    }

    /// Species `name` in the resolved species table.
    pub(super) fn species(&self, name: &str) -> Option<&Species> {
        self.species.get(name)
    }
}
