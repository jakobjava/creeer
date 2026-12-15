//! Shaft formation pass and node rebuild (split from
//! `hot_site_shaft_reduce.rs` for the 400-line limit): the
//! melt-gated compound formation (slag) and the per-node bulk
//! rebuild after conversion.

use super::hot_site_data::{ReductionTable, Row};
use super::hot_site_shaft::ShaftSite;
use super::hot_site_shaft_reduce::{ConvertOutcome, add_part, gibbs_exp, part_kg};
use creeer_chem::shrinking::Particle;
use creeer_materials::MaterialTable;
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::{Phase, R};

impl ShaftSite {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn form_row(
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
        let Row::Formation {
            species,
            partner,
            partner_per_mol,
            products,
            co_per_mol,
            carbon_per_mol,
            reductant,
            oxidised,
            donor,
            min_temp_k,
            ..
        } = row
        else {
            unreachable!("filtered by caller")
        };
        if temp_k < *min_temp_k {
            return;
        }
        let (density, film, diffusivity, _, _) = row.particle();
        let reactant = table.species(species).expect("checked at load");
        let molar_kg = reactant.molar_mass;
        let have_kg = part_kg(parts, species);
        if have_kg <= 0.0 {
            return;
        }
        let have_mol = have_kg / molar_kg;
        let partner_sp = table.species(partner).expect("checked at load");
        let red_sp = table.species(reductant).expect("checked at load");
        let ox_sp = table.species(oxidised).expect("checked at load");
        // Gross driving from the full reaction Gibbs balance
        // (solid activities unity; gas ratio as in Reduction).
        let mut dg = -reactant.g(temp_k)
            - partner_per_mol * partner_sp.g(temp_k)
            - co_per_mol * red_sp.g(temp_k)
            + co_per_mol * ox_sp.g(temp_k);
        for (name, nu) in products {
            dg += nu * table.species(name).expect("checked at load").g(temp_k);
        }
        let k_root = gibbs_exp(-dg / (co_per_mol * R * temp_k));
        let driving = self.layer_concentration(layer, reductant, temp_k)
            - self.layer_concentration(layer, oxidised, temp_k) / k_root;
        // Conversion derived: reactant left over reactant-equivalents
        // (left + solid products made, per mole of reactant).
        let mut denom_mol = have_mol;
        for (name, nu) in products {
            let product = table.species(name).expect("checked at load");
            if product.phase != Phase::Gas {
                denom_mol += (part_kg(parts, name) / product.molar_mass) / nu;
            }
        }
        if denom_mol <= 0.0 {
            return;
        }
        let x0 = (1.0 - have_mol / denom_mol).clamp(0.0, 1.0);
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
        let available = (self.layer_moles(layer, reductant) - already).max(0.0);
        delta_mol = delta_mol.min(available / co_per_mol);
        let partner_mol = part_kg(parts, partner) / partner_sp.molar_mass;
        delta_mol = delta_mol.min((partner_mol / partner_per_mol).max(0.0));
        let donor_kgmol = table
            .species(donor)
            .map_or_else(|| atomic_weight(6) * 1e-3, |sp| sp.molar_mass);
        let donor_mol_per_kg = 1.0 / donor_kgmol;
        if *carbon_per_mol > 0.0 {
            let donor_avail_mol = part_kg(parts, donor) * donor_mol_per_kg;
            delta_mol = delta_mol.min((donor_avail_mol / carbon_per_mol).max(0.0));
        }
        if delta_mol <= 0.0 {
            return;
        }
        match reserved.iter_mut().find(|(n, _)| n == reductant) {
            Some((_, v)) => *v += delta_mol * co_per_mol,
            None => reserved.push((reductant.clone(), delta_mol * co_per_mol)),
        }
        add_part(parts, species, -delta_mol * molar_kg);
        add_part(
            parts,
            partner,
            -delta_mol * partner_per_mol * partner_sp.molar_mass,
        );
        for (name, nu) in products {
            let product = table.species(name).expect("checked at load");
            let moles = delta_mol * nu;
            if product.phase == Phase::Gas {
                self.book_layer_moles(layer, name, moles);
            } else {
                add_part(parts, name, moles * product.molar_mass);
            }
        }
        if *carbon_per_mol > 0.0 {
            add_part(parts, donor, -delta_mol * carbon_per_mol / donor_mol_per_kg);
            self.book_layer_moles(layer, oxidised, delta_mol * carbon_per_mol);
        }
        let mut dh = -reactant.h(temp_k)
            - partner_per_mol * partner_sp.h(temp_k)
            - co_per_mol * red_sp.h(temp_k)
            + co_per_mol * ox_sp.h(temp_k);
        for (name, nu) in products {
            dh += nu * table.species(name).expect("checked at load").h(temp_k);
        }
        outcome.reaction_heat_j -= delta_mol * dh;
        outcome.formed_mol += delta_mol;
    }

    /// Rebuilds node `node_idx` from reacted parts (the S3 charge
    /// rebuild, per node): mass/composition from parts, cp
    /// mass-weighted at the node temperature, solid fraction from
    /// the constituents' melting intervals, reaction heat landed
    /// on the sensible enthalpy (pre-conversion mass x cp).
    pub(super) fn rebuild_node(
        &mut self,
        node_idx: usize,
        parts: Vec<(String, f64)>,
        temp_k: f64,
        reaction_j: f64,
        denom_j_per_k: f64,
        materials: &MaterialTable,
    ) {
        let table = self.reduction.clone().expect("convert checked");
        let parts: Vec<(String, f64)> = parts.into_iter().filter(|(_, k)| *k > 0.0).collect();
        let mass: f64 = parts.iter().map(|(_, k)| k).sum();
        if mass <= 0.0 {
            self.nodes[node_idx].mass = 0.0;
            self.nodes[node_idx].composition = Vec::new();
            return;
        }
        let bulk = &mut self.nodes[node_idx];
        let fallback_cp = bulk.specific_heat;
        let mut cp_energy_per_k = 0.0f64;
        let mut liquid_kg = 0.0f64;
        for (name, kg) in &parts {
            let cp = if let Some(sp) = table.species(name) {
                sp.cp(temp_k) / sp.molar_mass
            } else if let Some(material) = materials.get(name) {
                material.specific_heat.at(temp_k)
            } else {
                fallback_cp
            };
            cp_energy_per_k += kg * cp;
            if let Some(material) = materials.get(name)
                && let Some(melting) = material.melting
            {
                let share = if temp_k >= melting.liquidus {
                    1.0
                } else if temp_k <= melting.solidus {
                    0.0
                } else {
                    (temp_k - melting.solidus) / (melting.liquidus - melting.solidus)
                };
                liquid_kg += kg * share.clamp(0.0, 1.0);
            }
        }
        bulk.mass = mass;
        bulk.composition = parts.iter().map(|(n, k)| (n.clone(), k / mass)).collect();
        bulk.specific_heat = cp_energy_per_k / mass;
        bulk.phase_fraction_solid = (1.0 - liquid_kg / mass).clamp(0.0, 1.0);
        if denom_j_per_k > 0.0 {
            bulk.temperature = (temp_k + reaction_j / denom_j_per_k).max(1.0);
        }
    }
}

/// Malachite-equivalent moles present (the S3 derivation, free of
/// the site: reactant left + solid products made + metal made
/// from those products).
pub(super) fn calcination_denominator(
    table: &ReductionTable,
    parts: &[(String, f64)],
    row: &Row,
) -> f64 {
    let Row::Calcination {
        species, products, ..
    } = row
    else {
        return 0.0;
    };
    let reactant_mol =
        part_kg(parts, species) / table.species(species).expect("checked").molar_mass;
    let mut denom = reactant_mol;
    for (name, nu) in products {
        let product = table.species(name).expect("checked at load");
        if product.phase == Phase::Gas {
            continue;
        }
        denom += (part_kg(parts, name) / product.molar_mass) / nu;
        for reduction in table.rows().iter() {
            let Row::Reduction {
                species: oxide_name,
                metal,
                metal_atoms,
                metal_species,
                ..
            } = reduction
            else {
                continue;
            };
            if oxide_name != name {
                continue;
            }
            let z = *table
                .species(metal_species)
                .expect("checked")
                .formula
                .atoms
                .keys()
                .next()
                .expect("checked");
            let metal_mol = part_kg(parts, metal) / (atomic_weight(z) * 1e-3);
            denom += metal_mol / (nu * metal_atoms);
        }
    }
    denom
}
