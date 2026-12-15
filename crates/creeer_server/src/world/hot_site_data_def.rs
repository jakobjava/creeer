//! The `hearth.ron` row shape (split from `hot_site_data.rs` for the
//! 400-line limit): one pack row as written, built into a validated
//! `Row`. Units are SI quantity strings, the reaction-row form.

use super::hot_site_data::Row;
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

const DENSITY: Dimension = Dimension::MASS.div(Dimension::LENGTH.pow(3));
const VELOCITY: Dimension = Dimension::LENGTH.div(Dimension::TIME);
const DIFFUSIVITY: Dimension = Dimension::LENGTH.pow(2).div(Dimension::TIME);
const MOLAR_ENERGY: Dimension = Dimension::ENERGY.div(Dimension::AMOUNT);

fn quantity(text: &str, dim: Dimension) -> Result<f64, String> {
    parse_as(text, dim).map_err(|e| format!("hearth: {e}"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RowDef {
    species: String,
    kind: String,
    density: String,
    film: String,
    diffusivity: String,
    surface_a: f64,
    activation: String,
    #[serde(default)]
    products: Vec<(String, f64)>,
    /// Reduction-only fields: empty/zero on calcination rows (the
    /// kind match in `build` refuses a reduction row missing them).
    #[serde(default)]
    metal: String,
    #[serde(default)]
    metal_species: String,
    #[serde(default)]
    metal_atoms: f64,
    #[serde(default)]
    co_per_mol: f64,
    #[serde(default)]
    carbon_per_mol: f64,
    /// Gas species the reduction consumes (the reductant, e.g. CO)
    /// and the gas species its net cycle exports (oxidised, e.g. CO2).
    #[serde(default)]
    reductant: String,
    #[serde(default)]
    oxidised: String,
    /// Charge constituent supplying the cycle's carbon (the donor,
    /// e.g. C(gr) for charcoal carbon; any constituent name).
    #[serde(default)]
    donor: String,
}

impl RowDef {
    pub(super) fn build(self) -> Result<Row, String> {
        let density = quantity(&self.density, DENSITY)?;
        let film = quantity(&self.film, VELOCITY)?;
        let diffusivity = quantity(&self.diffusivity, DIFFUSIVITY)?;
        let activation = quantity(&self.activation, MOLAR_ENERGY)?;
        let species_name = self.species.clone();
        let check = |what: &str, v: f64, allow_zero: bool| -> Result<f64, String> {
            let ok = v.is_finite() && (v > 0.0 || (allow_zero && v == 0.0));
            if ok {
                Ok(v)
            } else {
                Err(format!(
                    "hearth {}: {what} {v} must be positive",
                    species_name
                ))
            }
        };
        check("density", density, false)?;
        check("film", film, false)?;
        check("diffusivity", diffusivity, false)?;
        check("surface_a", self.surface_a, false)?;
        check("activation", activation, true)?;
        match self.kind.as_str() {
            "calcination" => {
                if self.products.is_empty() {
                    return Err(format!(
                        "hearth {}: calcination names no products",
                        self.species
                    ));
                }
                for (_, nu) in &self.products {
                    check("product stoichiometry", *nu, false)?;
                }
                Ok(Row::Calcination {
                    species: self.species,
                    density,
                    film,
                    diffusivity,
                    surface_a: self.surface_a,
                    activation,
                    products: self.products,
                })
            }
            "reduction" => {
                let surface_a = self.surface_a;
                let RowDef {
                    species,
                    metal,
                    metal_species,
                    metal_atoms,
                    co_per_mol: co,
                    carbon_per_mol: carbon,
                    reductant,
                    oxidised,
                    donor,
                    ..
                } = self;
                if metal.is_empty()
                    || metal_species.is_empty()
                    || reductant.is_empty()
                    || oxidised.is_empty()
                    || donor.is_empty()
                {
                    return Err(format!(
                        "hearth {species}: a reduction row needs metal, metal_species, \
                         reductant, oxidised and donor"
                    ));
                }
                check("metal_atoms", metal_atoms, false)?;
                check("co_per_mol", co, false)?;
                check("carbon_per_mol", carbon, true)?;
                Ok(Row::Reduction {
                    species,
                    density,
                    film,
                    diffusivity,
                    surface_a,
                    activation,
                    metal,
                    metal_species,
                    metal_atoms,
                    co_per_mol: co,
                    carbon_per_mol: carbon,
                    reductant,
                    oxidised,
                    donor,
                })
            }
            other => Err(format!("hearth {}: unknown kind {other:?}", self.species)),
        }
    }
}
