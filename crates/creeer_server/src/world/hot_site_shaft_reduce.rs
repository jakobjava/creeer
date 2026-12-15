//! Shaft node conversion (G3.2 S4, ADR-0056 addendum): the S3
//! crucible reduction step walked per shaft node against that
//! node's own hearth layer gas (node 0 is the top; layer 0 is the
//! inlet — node `i` reads layer `n-1-i`). Order per node (stated,
//! deterministic): calcination, then gas reductions, then compound
//! formations (slag), each one `Particle::convert` per (species,
//! grain-class) — here the node's single grain class — then the
//! node bulk is rebuilt from the reacted parts with reaction heat
//! on its sensible enthalpy (the S3 charge books, per node).
//! Formation rows apply only at/above their `min_temp_k` (no melt,
//! no reaction) — a data gate, not a node special case.

use super::hot_site_data::{ReductionTable, Row};
use super::hot_site_shaft::ShaftSite;
use creeer_chem::shrinking::Particle;
use creeer_materials::MaterialTable;
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::{Phase, R};
use creeer_sim::items::Bulk;

/// One node conversion's outcome (summed into the shaft book).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ConvertOutcome {
    pub(super) calcined_mol: f64,
    pub(super) reduced_mol: f64,
    pub(super) formed_mol: f64,
    pub(super) reaction_heat_j: f64,
    pub(super) converts: usize,
}

pub(super) fn part_kg(parts: &[(String, f64)], name: &str) -> f64 {
    parts
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, k)| *k)
}

pub(super) fn add_part(parts: &mut Vec<(String, f64)>, name: &str, delta: f64) {
    match parts.iter_mut().find(|(n, _)| n == name) {
        Some((_, k)) => *k += delta,
        None => parts.push((name.to_string(), delta)),
    }
}

pub(super) fn gibbs_exp(exponent: f64) -> f64 {
    creeer_math::det::exp(exponent.clamp(-100.0, 100.0))
}

fn metal_species_at<'a>(
    table: &'a ReductionTable,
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

/// Kilograms of `name` in `bulk` (0 when absent).
pub(super) fn kg_of(bulk: &Bulk, name: &str) -> f64 {
    bulk.composition
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, share)| share * bulk.mass)
}

impl ShaftSite {
    /// Layer index node `node_idx` (0 = top) exchanges with.
    pub(super) fn layer_of_node(&self, node_idx: usize) -> usize {
        self.nodes.len() - 1 - node_idx
    }

    /// Moles of `name` in layer `layer`'s gas now.
    pub(super) fn layer_moles(&self, layer: usize, name: &str) -> f64 {
        let Some(j) = self.hearth.sys.index(name) else {
            return 0.0;
        };
        self.hearth
            .layers
            .get(layer)
            .map_or(0.0, |l| l.moles.get(j).copied().unwrap_or(0.0))
    }

    /// Concentration (mol/m3) of `name` at `temp_k` in layer `layer`.
    pub(super) fn layer_concentration(&self, layer: usize, name: &str, temp_k: f64) -> f64 {
        let Some(j) = self.hearth.sys.index(name) else {
            return 0.0;
        };
        let Some(l) = self.hearth.layers.get(layer) else {
            return 0.0;
        };
        l.mole_fraction(&self.hearth.sys, j) * l.pressure_pa / (R * temp_k)
    }

    /// Books `moles` of `name` into layer `layer`'s gas.
    pub(super) fn book_layer_moles(&mut self, layer: usize, name: &str, moles: f64) {
        if moles == 0.0 {
            return;
        }
        let Some(j) = self.hearth.sys.index(name) else {
            return;
        };
        if let Some(l) = self.hearth.layers.get_mut(layer)
            && j < l.moles.len()
        {
            l.moles[j] = (l.moles[j] + moles).max(0.0);
        }
    }

    /// One conversion pass over node `node_idx` (see module docs).
    pub(super) fn convert_node(
        &mut self,
        node_idx: usize,
        dt: f64,
        materials: &MaterialTable,
    ) -> ConvertOutcome {
        let mut outcome = ConvertOutcome::default();
        let Some(table) = self.reduction.clone() else {
            return outcome;
        };
        let layer = self.layer_of_node(node_idx);
        let bulk0 = self.nodes[node_idx].clone();
        let radius = bulk0.grain * 0.5;
        if radius <= 0.0 || bulk0.mass <= 0.0 {
            return outcome;
        }
        let temp_k = bulk0.temperature;
        let denom_j_per_k = bulk0.mass * bulk0.specific_heat;
        let mut parts: Vec<(String, f64)> = bulk0
            .composition
            .iter()
            .map(|(n, share)| (n.clone(), share * bulk0.mass))
            .filter(|(_, k)| *k > 0.0)
            .collect();
        let mut reserved: Vec<(String, f64)> = Vec::new();

        // Calcination (the S3 pass at this node's layer).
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
            let dg: f64 = products
                .iter()
                .map(|(name, nu)| nu * table.species(name).expect("checked").g(temp_k))
                .sum::<f64>()
                - reactant.g(temp_k);
            let c_pair_eq = gibbs_exp(-dg / (2.0 * R * temp_k)) * 1.0e5 / (R * temp_k);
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
                    .map(|name| self.layer_concentration(layer, name, temp_k))
                    .sum::<f64>()
                    * mean
            };
            let driving = c_pair_eq - c_actual;
            let denom_mol =
                super::hot_site_shaft_form::calcination_denominator(&table, &parts, row);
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
            outcome.converts += 1;
            if x1 <= x0 || x0 >= 1.0 {
                continue;
            }
            let delta_mol = have_mol * (x1 - x0) / (1.0 - x0);
            add_part(&mut parts, species, -delta_mol * molar_kg);
            for (name, nu) in products {
                let product = table.species(name).expect("checked at load");
                let moles = delta_mol * nu;
                if product.phase == Phase::Gas {
                    self.book_layer_moles(layer, name, moles);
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

        // Gas reductions (the S3 cycle book at this node's layer).
        for row in table
            .rows()
            .iter()
            .filter(|r| matches!(r, Row::Reduction { .. }))
        {
            self.reduce_row(
                row,
                layer,
                &table,
                &mut parts,
                &mut reserved,
                radius,
                temp_k,
                dt,
                &mut outcome,
            );
        }

        // Compound formations (slag), melt-gated by row data.
        for row in table
            .rows()
            .iter()
            .filter(|r| matches!(r, Row::Formation { .. }))
        {
            self.form_row(
                row,
                layer,
                &table,
                &mut parts,
                &mut reserved,
                radius,
                temp_k,
                dt,
                &mut outcome,
            );
        }

        self.rebuild_node(
            node_idx,
            parts,
            temp_k,
            outcome.reaction_heat_j,
            denom_j_per_k,
            materials,
        );
        outcome
    }

    #[allow(clippy::too_many_arguments)]
    fn reduce_row(
        &mut self,
        row: &Row,
        layer: usize,
        table: &ReductionTable,
        parts: &mut Vec<(String, f64)>,
        reserved: &mut Vec<(String, f64)>,
        radius: f64,
        temp_k: f64,
        dt: f64,
        outcome: &mut ConvertOutcome,
    ) {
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
            unreachable!("filtered by caller")
        };
        let (density, film, diffusivity, _, _) = row.particle();
        let oxide = table.species(species).expect("checked at load");
        let molar_kg = oxide.molar_mass;
        let have_kg = part_kg(parts, species);
        if have_kg <= 0.0 {
            return;
        }
        let have_mol = have_kg / molar_kg;
        let metal_sp = metal_species_at(table, metal_species, temp_k);
        let co_sp = table.species(reductant).expect("checked at load");
        let co2_sp = table.species(oxidised).expect("checked at load");
        let dg = metal_atoms * metal_sp.g(temp_k) + co_per_mol * co2_sp.g(temp_k)
            - oxide.g(temp_k)
            - co_per_mol * co_sp.g(temp_k);
        let k_root = gibbs_exp(-dg / (co_per_mol * R * temp_k));
        let driving = self.layer_concentration(layer, reductant, temp_k)
            - self.layer_concentration(layer, oxidised, temp_k) / k_root;
        let metal_z = *metal_sp.formula.atoms.keys().next().expect("checked");
        let metal_kgmol = atomic_weight(metal_z) * 1e-3;
        let metal_atoms_mol = part_kg(parts, metal) / metal_kgmol;
        let oxide_atoms_mol = have_mol * metal_atoms;
        let denom_atoms = metal_atoms_mol + oxide_atoms_mol;
        if denom_atoms <= 0.0 {
            return;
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
        outcome.converts += 1;
        if x1 <= x0 || x0 >= 1.0 {
            return;
        }
        let mut delta_mol = have_mol * (x1 - x0) / (1.0 - x0);
        let already = reserved
            .iter()
            .find(|(n, _)| n == reductant)
            .map_or(0.0, |(_, v)| *v);
        if *co_per_mol > 0.0 {
            let available = (self.layer_moles(layer, reductant) - already).max(0.0);
            delta_mol = delta_mol.min(available / co_per_mol);
        }
        let donor_kgmol = table
            .species(donor)
            .map_or_else(|| atomic_weight(6) * 1e-3, |sp| sp.molar_mass);
        let donor_mol_per_kg = 1.0 / donor_kgmol;
        if *carbon_per_mol > 0.0 {
            let donor_avail_mol = part_kg(parts, donor) * donor_mol_per_kg;
            let cap = donor_avail_mol / carbon_per_mol;
            delta_mol = delta_mol.min(cap.max(0.0));
        }
        if delta_mol <= 0.0 {
            return;
        }
        match reserved.iter_mut().find(|(n, _)| n == reductant) {
            Some((_, v)) => *v += delta_mol * co_per_mol,
            None => reserved.push((reductant.clone(), delta_mol * co_per_mol)),
        }
        add_part(parts, species, -delta_mol * molar_kg);
        add_part(parts, metal, delta_mol * metal_atoms * metal_kgmol);
        if *carbon_per_mol > 0.0 {
            add_part(parts, donor, -delta_mol * carbon_per_mol / donor_mol_per_kg);
            self.book_layer_moles(layer, oxidised, delta_mol * carbon_per_mol);
        }
        let dh = metal_atoms * metal_sp.h(temp_k) + co_per_mol * co2_sp.h(temp_k)
            - oxide.h(temp_k)
            - co_per_mol * co_sp.h(temp_k);
        outcome.reaction_heat_j -= delta_mol * dh;
        outcome.reduced_mol += delta_mol;
    }
}
