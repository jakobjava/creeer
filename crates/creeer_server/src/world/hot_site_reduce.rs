//! Crucible charge conversion (G3.2 S3, ADR-0056 addendum): the
//! operator-split reduction step inside a hot site. Order per site-step
//! (stated, deterministic): (1) the hearth steps the bed and its
//! stratified gas; (2) the charge exchanges radiation (in
//! `hot_site.rs`); (3) this step converts charge species at the
//! post-exchange charge temperature against the hearth's reducing
//! (top) layer gas, then books the reaction heat into the charge's
//! sensible enthalpy.
//!
//! Kinetics are Levenspiel's shrinking core (`creeer_chem`, the shipped
//! char-oxidation law): one `Particle::convert` per distinct
//! (species, grain-class) — here the bulk's single grain class — per
//! step, never per particle. Conversion `x` is not stored: it is
//! derived from the composition each step (metal made over metal +
//! oxide left, malachite left over malachite-equivalents present), so
//! caps below and site rebuilds re-derive the same state from the
//! persisted bulk. The population reading is stated: every grain of a
//! species shares the bulk's grain size and conversion history.
//!
//! Driving concentrations (mol/m3 at the charge temperature):
//! - reduction: `C_CO - C_CO2 / K^(1/co)` with `K = exp(-dG/RT)` from
//!   the species Gibbs energies (the reversible form documented in
//!   `shrinking.rs`); compositions from the top layer, the layer a
//!   crucible buried in the bed mouths into.
//! - calcination: `sqrt(Kp) * p_deg - (C_CO2 + C_H2O)/2` with
//!   `Kp = exp(-dG/RT)` for reactant -> products (each product pair at
//!   `sqrt(Kp)` bar in equilibrium from the pure reactant).
//!
//! Gas and carbon book (the crucible gas cycle, stated): reduction
//! consumes CO at the particle and makes CO2; the charge's own carbon
//! regenerates CO from that CO2 in the crucible (`C + CO2 -> 2CO`, the
//! same Boudouard change the hearth layers book in the bed). Net
//! external fluxes per mole of oxide reduced are therefore charge
//! carbon `-carbon_per_mol` and top-layer CO2 `+carbon_per_mol`; the
//! gross CO consumption still caps the step at the top layer's CO
//! inventory (the mouth-exchange budget per step). Calcination gases
//! book mole-for-mole into the top layer. Reaction heat is the species
//! enthalpy change at the charge temperature, booked to the charge
//! sensible enthalpy; the gas-side enthalpy of the mole edits lands in
//! the hearth's next step feed (the ore-site global energy ledger is a
//! recorded limit, ADR-0056 addendum).

use super::hot_site::HotSite;
use super::hot_site_data::Row;
use creeer_chem::shrinking::Particle;
use creeer_materials::MaterialTable;
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::{Phase, R};

/// Cumulative reduction books (mol) and the last step's convert count.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReductionBook {
    /// Malachite-equivalent moles calcined since the site was built.
    pub calcined_mol: f64,
    /// Oxide moles reduced since the site was built (all rows).
    pub reduced_mol: f64,
    /// Calcination CO2 booked into the top layer (mol).
    pub co2_mol: f64,
    /// Calcination H2O booked into the top layer (mol).
    pub h2o_mol: f64,
    /// `Particle::convert` calls in the last step (one per acting
    /// (species, grain-class); never per particle).
    pub converts_last_step: usize,
}

/// One step's conversion outcome (passes into `SiteOutput`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ReduceOutcome {
    pub(super) calcined_mol: f64,
    pub(super) reduced_mol: f64,
    pub(super) co2_mol: f64,
    pub(super) h2o_mol: f64,
    pub(super) reaction_heat_j: f64,
}

/// Kilograms of constituent `name` in a (name, kg) parts list.
pub(super) fn part_kg(parts: &[(String, f64)], name: &str) -> f64 {
    parts
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, k)| *k)
}

/// Adds `delta` kg (either sign) to constituent `name`, creating it.
fn add_part(parts: &mut Vec<(String, f64)>, name: &str, delta: f64) {
    match parts.iter_mut().find(|(n, _)| n == name) {
        Some((_, k)) => *k += delta,
        None => parts.push((name.to_string(), delta)),
    }
}

/// `exp` of a clamped Gibbs exponent (K up to e^100 reads as "far past
/// equilibrium" without overflow; e^-100 as zero driving).
fn gibbs_exp(exponent: f64) -> f64 {
    creeer_math::det::exp(exponent.clamp(-100.0, 100.0))
}

/// The metal species whose polynomial covers `temp_k`: the row's solid
/// metal within its range, else its liquid variant (`Cu(L)`, `Sn(L)` —
/// the NASA table carries both; extrapolating the solid polynomial
/// hundreds of kelvin past melting books nonsense enthalpies).
fn metal_species_at<'a>(
    table: &'a super::hot_site_data::ReductionTable,
    name: &str,
    temp_k: f64,
) -> &'a creeer_materials::species::Species {
    let solid = table.species(name).expect("checked at load");
    if solid.covers(temp_k) {
        return solid;
    }
    let base = name.split('(').next().unwrap_or(name);
    let liquid_name = format!("{base}(L)");
    match table.species(&liquid_name) {
        Some(liquid) if liquid.covers(temp_k) || temp_k > solid.range().1 => liquid,
        _ => solid,
    }
}

impl HotSite {
    /// Attaches the reduction pack table (the production build path
    /// for species-named ore charges; a metal-row charge steps without
    /// it exactly as S2 shipped).
    pub fn with_reduction(mut self, table: super::hot_site_data::ReductionTable) -> Self {
        self.reduction = Some(std::sync::Arc::new(table));
        self
    }

    /// The cumulative conversion books (see [`ReductionBook`]). No
    /// production reader yet (the rig tests are the consumer); the
    /// allowance is deliberate, like `set_airflow_m3_s`.
    #[allow(dead_code)]
    pub fn reduction_book(&self) -> &ReductionBook {
        &self.book
    }

    /// One conversion step (see the module docs). No-op when no
    /// reduction table is attached or the charge carries no grain.
    pub(super) fn reduce_step(&mut self, dt: f64, materials: &MaterialTable) -> ReduceOutcome {
        self.book.converts_last_step = 0;
        let Some(table) = self.reduction.clone() else {
            return ReduceOutcome::default();
        };
        let bulk = self.charge.bulk().clone();
        let radius = bulk.grain * 0.5;
        if radius <= 0.0 || bulk.mass <= 0.0 {
            return ReduceOutcome::default();
        }
        let temp_k = bulk.temperature;
        let denom_j_per_k = bulk.mass * bulk.specific_heat;
        let mut parts: Vec<(String, f64)> = bulk
            .composition
            .iter()
            .map(|(n, share)| (n.clone(), share * bulk.mass))
            .filter(|(_, k)| *k > 0.0)
            .collect();
        let mut outcome = ReduceOutcome::default();
        // Gross reductant already reserved this step, per gas name
        // (rows name their reductant; budgets are per-name, M4).
        let mut reserved: Vec<(String, f64)> = Vec::new();

        // Calcination first (the oxide it makes is reducible next step
        // onward within this same step's reduction pass below).
        for row in table
            .rows()
            .iter()
            .filter(|r| matches!(r, Row::Calcination { .. }))
        {
            let Row::Calcination {
                species, products, ..
            } = row
            else {
                unreachable!("filtered above")
            };
            let (density, film, diffusivity, _, _) = row.particle();
            let reactant = table.species(species).expect("checked at load");
            let molar_kg = reactant.molar_mass;
            let have_kg = part_kg(&parts, species);
            if have_kg <= 0.0 {
                continue;
            }
            let have_mol = have_kg / molar_kg;
            // Equilibrium product-pair concentration at the charge T.
            let dg: f64 = products
                .iter()
                .map(|(name, nu)| nu * table.species(name).expect("checked").g(temp_k))
                .sum::<f64>()
                - reactant.g(temp_k);
            let c_pair_eq = gibbs_exp(-dg / (2.0 * R * temp_k)) * 1.0e5 / (R * temp_k);
            // Actual product pressures: the row's own gas products in
            // the top layer (generic over the products list, M4).
            let gas_products: Vec<&str> = products
                .iter()
                .map(|(name, _)| name.as_str())
                .filter(|name| table.species(name).expect("checked").phase == Phase::Gas)
                .collect();
            let c_actual = if gas_products.is_empty() {
                0.0
            } else {
                #[allow(clippy::cast_precision_loss)]
                let mean = (gas_products.len() as f64).recip();
                gas_products
                    .iter()
                    .map(|name| self.top_concentration(name, temp_k))
                    .sum::<f64>()
                    * mean
            };
            let driving = c_pair_eq - c_actual;
            // Conversion derived from the composition: malachite left
            // over malachite-equivalents (left + oxide made + metal made).
            let denom_mol = self.calcination_denominator(&table, &parts, row);
            if denom_mol <= 0.0 {
                continue;
            }
            let x0 = (1.0 - have_mol / denom_mol).clamp(0.0, 1.0);
            let particle = Particle {
                radius,
                density: density / molar_kg,
                b: 1.0,
                film,
                diffusivity,
                surface: row.surface_at(temp_k),
            };
            let x1 = particle.convert(x0, driving, dt);
            self.book.converts_last_step += 1;
            if x1 <= x0 || x0 >= 1.0 {
                continue;
            }
            let delta_mol = have_mol * (x1 - x0) / (1.0 - x0);
            add_part(&mut parts, species, -delta_mol * molar_kg);
            for (name, nu) in products {
                let product = table.species(name).expect("checked at load");
                let moles = delta_mol * nu;
                if product.phase == Phase::Gas {
                    self.book_top_moles(name, moles);
                    // Book labels (reporting fields, not physics): the
                    // two gas streams the hearth book reports.
                    if name == "CO2" {
                        outcome.co2_mol += moles;
                    } else if name == "H2O" {
                        outcome.h2o_mol += moles;
                    }
                } else {
                    add_part(&mut parts, name, moles * product.molar_mass);
                }
            }
            let dh: f64 = products
                .iter()
                .map(|(name, nu)| nu * table.species(name).expect("checked").h(temp_k))
                .sum::<f64>()
                - reactant.h(temp_k);
            outcome.reaction_heat_j -= delta_mol * dh;
            outcome.calcined_mol += delta_mol;
        }

        // Reductions (each row acts on its oxide's own inventory).
        for row in table
            .rows()
            .iter()
            .filter(|r| matches!(r, Row::Reduction { .. }))
        {
            let Row::Reduction {
                species,
                metal,
                metal_species,
                metal_atoms,
                co_per_mol,
                carbon_per_mol,
                reductant,
                oxidised,
                donor,
                ..
            } = row
            else {
                unreachable!("filtered above")
            };
            let (density, film, diffusivity, _, _) = row.particle();
            let oxide = table.species(species).expect("checked at load");
            let molar_kg = oxide.molar_mass;
            let have_kg = part_kg(&parts, species);
            if have_kg <= 0.0 {
                continue;
            }
            let have_mol = have_kg / molar_kg;
            let metal_sp = metal_species_at(&table, metal_species, temp_k);
            // Reductant/oxidised gas names are row data (M4); resolving
            // them in the hearth `System` is the API-forced lookup.
            let co_sp = table.species(reductant).expect("checked at load");
            let co2_sp = table.species(oxidised).expect("checked at load");
            let dg = metal_atoms * metal_sp.g(temp_k) + co_per_mol * co2_sp.g(temp_k)
                - oxide.g(temp_k)
                - co_per_mol * co_sp.g(temp_k);
            let k_root = gibbs_exp(-dg / (co_per_mol * R * temp_k));
            let driving = self.top_concentration(reductant, temp_k)
                - self.top_concentration(oxidised, temp_k) / k_root;
            // Conversion derived: metal made over metal + oxide left
            // (metal atoms, both sides).
            let metal_z = *metal_sp.formula.atoms.keys().next().expect("checked");
            let metal_kgmol = atomic_weight(metal_z) * 1e-3;
            let metal_atoms_mol = part_kg(&parts, metal) / metal_kgmol;
            let oxide_atoms_mol = have_mol * metal_atoms;
            let denom_atoms = metal_atoms_mol + oxide_atoms_mol;
            if denom_atoms <= 0.0 {
                continue;
            }
            let x0 = (metal_atoms_mol / denom_atoms).clamp(0.0, 1.0);
            let particle = Particle {
                radius,
                density: density / molar_kg,
                b: 1.0 / co_per_mol,
                film,
                diffusivity,
                surface: row.surface_at(temp_k),
            };
            let x1 = particle.convert(x0, driving, dt);
            self.book.converts_last_step += 1;
            if x1 <= x0 || x0 >= 1.0 {
                continue;
            }
            let mut delta_mol = have_mol * (x1 - x0) / (1.0 - x0);
            // Mouth-exchange budget: gross reductant the top layer
            // holds now, less what earlier rows reserved this step.
            let already = reserved
                .iter()
                .find(|(n, _)| n == reductant)
                .map_or(0.0, |(_, v)| *v);
            if *co_per_mol > 0.0 {
                let available = (self.top_layer_moles(reductant) - already).max(0.0);
                delta_mol = delta_mol.min(available / co_per_mol);
            }
            // The row's donor constituent regenerates the reductant
            // (net cycle book). Donor moles per kg: its species molar
            // mass where the donor is a species, else carbon's weight
            // (an unnamed donor constituent is booked as carbon).
            let donor_kgmol = table
                .species(donor)
                .map_or_else(|| atomic_weight(6) * 1e-3, |sp| sp.molar_mass);
            let donor_mol_per_kg = 1.0 / donor_kgmol;
            if *carbon_per_mol > 0.0 {
                let donor_avail_mol = part_kg(&parts, donor) * donor_mol_per_kg;
                let cap = donor_avail_mol / carbon_per_mol;
                delta_mol = delta_mol.min(cap.max(0.0));
            }
            if delta_mol <= 0.0 {
                continue;
            }
            match reserved.iter_mut().find(|(n, _)| n == reductant) {
                Some((_, v)) => *v += delta_mol * co_per_mol,
                None => reserved.push((reductant.clone(), delta_mol * co_per_mol)),
            }
            add_part(&mut parts, species, -delta_mol * molar_kg);
            add_part(&mut parts, metal, delta_mol * metal_atoms * metal_kgmol);
            if *carbon_per_mol > 0.0 {
                add_part(
                    &mut parts,
                    donor,
                    -delta_mol * carbon_per_mol / donor_mol_per_kg,
                );
                // Net oxidised-gas export of the cycle into the top layer.
                self.book_top_moles(oxidised, delta_mol * carbon_per_mol);
            }
            let dh = metal_atoms * metal_sp.h(temp_k) + co_per_mol * co2_sp.h(temp_k)
                - oxide.h(temp_k)
                - co_per_mol * co_sp.h(temp_k);
            outcome.reaction_heat_j -= delta_mol * dh;
            outcome.reduced_mol += delta_mol;
        }

        self.book.calcined_mol += outcome.calcined_mol;
        self.book.reduced_mol += outcome.reduced_mol;
        self.book.co2_mol += outcome.co2_mol;
        self.book.h2o_mol += outcome.h2o_mol;
        self.rebuild_charge_bulk(
            parts,
            temp_k,
            outcome.reaction_heat_j,
            denom_j_per_k,
            materials,
        );
        outcome
    }
}
