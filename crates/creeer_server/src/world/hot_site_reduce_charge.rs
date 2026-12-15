//! Charge-bulk book for the reduction step (G3.2 S3): deriving
//! conversion state from the composition and rebuilding the reacted
//! charge bulk. Split from `hot_site_reduce.rs` for the 400-line
//! limit; the step order and gas/carbon books live there.

use super::hot_site::HotSite;
use super::hot_site_data::Row;
use super::hot_site_reduce::part_kg;
use creeer_materials::MaterialTable;
use creeer_materials::elements::atomic_weight;
use creeer_materials::species::{Phase, R};

impl HotSite {
    /// Malachite-equivalent moles present (reactant left + solid
    /// products made + metal made from those products), the derivation
    /// denominator for calcination conversion.
    pub(super) fn calcination_denominator(
        &self,
        table: &super::hot_site_data::ReductionTable,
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
            // Metal made by reducing this solid product counts too
            // (metal atoms over atoms per product mole, per reactant).
            for reduction in table.rows().iter() {
                let Row::Reduction {
                    species: oxide_name,
                    metal,
                    metal_atoms,
                    ..
                } = reduction
                else {
                    continue;
                };
                if oxide_name != name {
                    continue;
                }
                let metal_sp_name = match reduction {
                    Row::Reduction { metal_species, .. } => metal_species.clone(),
                    _ => unreachable!(),
                };
                let z = *table
                    .species(&metal_sp_name)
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

    /// Rebuilds the charge bulk from reacted constituents: mass and
    /// composition from the parts, specific heat mass-weighted at the
    /// charge temperature (species curves, material rows where the
    /// constituent is one, the stored value otherwise), solid fraction
    /// from the metal rows' melting intervals, and the reaction heat
    /// landed on the sensible enthalpy (pre-step mass x cp, the
    /// operator split).
    pub(super) fn rebuild_charge_bulk(
        &mut self,
        parts: Vec<(String, f64)>,
        temp_k: f64,
        reaction_j: f64,
        denom_j_per_k: f64,
        materials: &MaterialTable,
    ) {
        let table = self.reduction.clone().expect("reduce_step checked");
        let parts: Vec<(String, f64)> = parts.into_iter().filter(|(_, k)| *k > 0.0).collect();
        let mass: f64 = parts.iter().map(|(_, k)| k).sum();
        if mass <= 0.0 {
            return;
        }
        let bulk = self.charge.bulk_mut();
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
    /// Moles of `name` in the hearth's top (reducing) layer gas now.
    pub(super) fn top_layer_moles(&self, name: &str) -> f64 {
        let Some(j) = self.hearth.sys.index(name) else {
            return 0.0;
        };
        self.hearth
            .layers
            .last()
            .map_or(0.0, |layer| layer.moles.get(j).copied().unwrap_or(0.0))
    }

    /// Concentration (mol/m3) of `name` at `temp_k` in the top layer's
    /// composition (the crucible gas at the charge temperature).
    pub(super) fn top_concentration(&self, name: &str, temp_k: f64) -> f64 {
        let Some(j) = self.hearth.sys.index(name) else {
            return 0.0;
        };
        let Some(layer) = self.hearth.layers.last() else {
            return 0.0;
        };
        layer.mole_fraction(&self.hearth.sys, j) * layer.pressure_pa / (R * temp_k)
    }

    /// Books `moles` of `name` into the top layer gas (calcination
    /// gases in, cycle CO2 out). The aggregate parcel re-syncs on the
    /// hearth's next step.
    pub(super) fn book_top_moles(&mut self, name: &str, moles: f64) {
        if moles == 0.0 {
            return;
        }
        let Some(j) = self.hearth.sys.index(name) else {
            return;
        };
        if let Some(layer) = self.hearth.layers.last_mut()
            && j < layer.moles.len()
        {
            layer.moles[j] = (layer.moles[j] + moles).max(0.0);
        }
    }
}
