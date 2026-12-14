//! The geology file format (`data/planets/<planet>_geology.ron`) and its conversion.

use super::deposits::DepositKind;
use super::rocks::RockTable;
use super::{Layer, Province};
use crate::elevation::Octaves;
use crate::planet::DataError;
use crate::tiles::{TILE_CELLS, level_spacing};
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename = "Geology")]
pub(super) struct GeologyDef {
    province_noise: OctavesDef,
    variation: String,
    provinces: Vec<ProvinceDef>,
    deposits: Vec<DepositDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OctavesDef {
    wavelength: String,
    octaves: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProvinceDef {
    name: String,
    elevation: (String, String),
    #[serde(default)]
    bias: f64,
    #[serde(default)]
    folds: Option<(String, String)>,
    column: Vec<LayerDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerDef {
    rock: String,
    #[serde(default)]
    thickness: Option<(String, String)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DepositDef {
    name: String,
    rock: String,
    provinces: Vec<String>,
    #[serde(default)]
    elevation: Option<(String, String)>,
    #[serde(default)]
    latitude: Option<(String, String)>,
    cell: String,
    chance: f64,
    size: (String, String),
    thickness: (String, String),
    depth: (String, String),
    irregularity: f64,
}

fn q(field: &str, text: &str, dim: Dimension) -> Result<f64, DataError> {
    parse_as(text, dim).map_err(|e| DataError(format!("{field}: {e}")))
}

/// An ordered range of quantities.
fn range(field: &str, r: &(String, String), dim: Dimension) -> Result<(f64, f64), DataError> {
    let (lo, hi) = (q(field, &r.0, dim)?, q(field, &r.1, dim)?);
    if lo <= hi {
        Ok((lo, hi))
    } else {
        Err(DataError(format!("{field}: range {r:?} is reversed")))
    }
}

/// A length that must be positive (a wavelength, a size): zero would divide by it in the
/// noise, or make a thing that can never be hit.
fn positive_length(field: &str, text: &str) -> Result<f64, DataError> {
    let value = q(field, text, Dimension::LENGTH)?;
    if value > 0.0 && value.is_finite() {
        Ok(value)
    } else {
        Err(DataError(format!("{field}: {text:?} must be positive")))
    }
}

fn length_range(field: &str, r: &(String, String)) -> Result<(f64, f64), DataError> {
    let (lo, hi) = range(field, r, Dimension::LENGTH)?;
    if lo >= 0.0 {
        Ok((lo, hi))
    } else {
        Err(DataError(format!("{field}: lengths must not be negative")))
    }
}

/// What the geology file turns into.
pub(super) struct Built {
    pub province_noise: Octaves,
    pub variation: f64,
    pub provinces: Vec<Province>,
    pub deposits: Vec<DepositKind>,
}

impl GeologyDef {
    pub(super) fn build(self, rocks: &RockTable, radius: f64) -> Result<Built, DataError> {
        let rock = |field: &str, name: &str| {
            rocks
                .rock(name)
                .ok_or_else(|| DataError(format!("{field}: unknown rock {name:?}")))
        };
        if self.provinces.is_empty() {
            return Err(DataError(
                "no provinces: a planet needs at least one".into(),
            ));
        }
        let mut provinces = Vec::with_capacity(self.provinces.len());
        for p in &self.provinces {
            let field = format!("provinces[{}]", p.name);
            let mut column = Vec::with_capacity(p.column.len());
            for (i, layer) in p.column.iter().enumerate() {
                let last = i + 1 == p.column.len();
                let thickness = match (&layer.thickness, last) {
                    (Some(t), false) => length_range(&format!("{field}.column[{i}]"), t)?,
                    (None, true) => (f64::INFINITY, f64::INFINITY),
                    (Some(_), true) => {
                        return Err(DataError(format!(
                            "{field}: the last layer continues down and has no thickness"
                        )));
                    }
                    (None, false) => {
                        return Err(DataError(format!("{field}.column[{i}] needs a thickness")));
                    }
                };
                column.push(Layer {
                    rock: rock(&field, &layer.rock)?,
                    thickness,
                });
            }
            if column.is_empty() {
                return Err(DataError(format!("{field}: empty column")));
            }
            let folds = match &p.folds {
                Some((a, w)) => {
                    let amplitude = q(&format!("{field}.folds"), a, Dimension::LENGTH)?;
                    if !amplitude.is_finite() {
                        return Err(DataError(format!("{field}.folds: {a:?} must be finite")));
                    }
                    Some((amplitude, positive_length(&format!("{field}.folds"), w)?))
                }
                None => None,
            };
            provinces.push(Province {
                name: p.name.clone(),
                elevation: range(
                    &format!("{field}.elevation"),
                    &p.elevation,
                    Dimension::LENGTH,
                )?,
                bias: p.bias,
                folds,
                column,
            });
        }
        let mut deposits = Vec::with_capacity(self.deposits.len());
        for d in &self.deposits {
            let field = format!("deposits[{}]", d.name);
            let province_ids = d
                .provinces
                .iter()
                .map(|name| {
                    provinces
                        .iter()
                        .position(|p| &p.name == name)
                        .ok_or_else(|| DataError(format!("{field}: unknown province {name:?}")))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let cell = positive_length(&format!("{field}.cell"), &d.cell)?;
            let size = length_range(&format!("{field}.size"), &d.size)?;
            if !(size.1 > 0.0 && size.1.is_finite()) {
                return Err(DataError(format!(
                    "{field}: size must reach a positive size"
                )));
            }
            let thickness = length_range(&format!("{field}.thickness"), &d.thickness)?;
            if !(thickness.1 > 0.0 && thickness.1.is_finite()) {
                return Err(DataError(format!(
                    "{field}: thickness must reach a positive thickness"
                )));
            }
            // A deposit must fit in its cell and the cells around it (deposits.rs).
            if size.1 * (1.0 + d.irregularity) > 0.45 * cell {
                return Err(DataError(format!("{field}: size too large for the cell")));
            }
            if !(0.0..=1.0).contains(&d.chance) || !(0.0..0.5).contains(&d.irregularity) {
                return Err(DataError(format!(
                    "{field}: chance or irregularity out of range"
                )));
            }
            // The deepest cube-sphere level whose tiles are at least `cell` wide.
            let level = (0..20u8)
                .take_while(|&l| level_spacing(radius, l) * TILE_CELLS as f64 * 0.75 >= cell)
                .last()
                .unwrap_or(0);
            let infinite = (f64::NEG_INFINITY, f64::INFINITY);
            deposits.push(DepositKind {
                name: d.name.clone(),
                rock: rock(&field, &d.rock)?,
                provinces: province_ids,
                elevation: match &d.elevation {
                    Some(e) => range(&format!("{field}.elevation"), e, Dimension::LENGTH)?,
                    None => infinite,
                },
                latitude: match &d.latitude {
                    Some(l) => range(&format!("{field}.latitude"), l, Dimension::NONE)?,
                    None => (0.0, std::f64::consts::FRAC_PI_2),
                },
                level,
                chance: d.chance,
                size,
                thickness,
                depth: length_range(&format!("{field}.depth"), &d.depth)?,
                irregularity: d.irregularity,
            });
        }
        Ok(Built {
            province_noise: Octaves {
                wavelength: positive_length("province_noise", &self.province_noise.wavelength)?,
                octaves: self.province_noise.octaves.clamp(1, 8),
                gain: 0.5,
            },
            variation: positive_length("variation", &self.variation)?,
            provinces,
            deposits,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rocks() -> RockTable {
        RockTable::parse(
            r#"[(name: "quartz", formula: "SiO2", density: "2650 kg/m^3", hardness: "11.5 GPa")]"#,
            r##"[(name: "granite", color: "#888888", porosity: 0.01, strength: Some("200 MPa"), surface_modulus: "50 GPa", surface_poisson: 0.25, minerals: [("quartz", 1.0)])]"##,
        )
        .expect("the tiny table parses")
    }

    /// The smallest geology that builds: one province of granite under a granite skin (one
    /// layer of zero-ish extent is fine; the bottom layer continues down).
    fn def() -> GeologyDef {
        GeologyDef {
            province_noise: OctavesDef {
                wavelength: "900 km".to_owned(),
                octaves: 2,
            },
            variation: "30 km".to_owned(),
            provinces: vec![ProvinceDef {
                name: "test".to_owned(),
                elevation: ("-1200 m".to_owned(), "10 km".to_owned()),
                bias: 0.0,
                folds: None,
                column: vec![
                    LayerDef {
                        rock: "granite".to_owned(),
                        thickness: Some(("0.3 m".to_owned(), "2 m".to_owned())),
                    },
                    LayerDef {
                        rock: "granite".to_owned(),
                        thickness: None,
                    },
                ],
            }],
            deposits: vec![],
        }
    }

    fn deposit() -> DepositDef {
        DepositDef {
            name: "test ore".to_owned(),
            rock: "granite".to_owned(),
            provinces: vec!["test".to_owned()],
            elevation: None,
            latitude: None,
            cell: "20 km".to_owned(),
            chance: 0.5,
            size: ("100 m".to_owned(), "200 m".to_owned()),
            thickness: ("10 m".to_owned(), "20 m".to_owned()),
            depth: ("10 m".to_owned(), "100 m".to_owned()),
            irregularity: 0.2,
        }
    }

    /// Degenerate numbers a mod pack might ship are refused at load, in the same style as
    /// the existing column checks: each of these otherwise panics on the first sample
    /// (no provinces), divides by zero into noise at infinity (zero wavelengths and
    /// variation: every layer becomes the bottom one), or makes a deposit that can never
    /// be hit (zero radii).
    #[test]
    fn degenerate_geology_is_refused_at_load() {
        let rocks = rocks();
        let build = |d: GeologyDef| d.build(&rocks, 500_000.0);
        assert!(build(def()).is_ok(), "the control geology builds");

        let mut no_provinces = def();
        no_provinces.provinces.clear();
        assert!(build(no_provinces).is_err(), "no provinces");

        let mut flat_variation = def();
        flat_variation.variation = "0 m".to_owned();
        assert!(build(flat_variation).is_err(), "variation 0 m");

        let mut flat_noise = def();
        flat_noise.province_noise.wavelength = "0 m".to_owned();
        assert!(build(flat_noise).is_err(), "province noise wavelength 0 m");

        let mut flat_folds = def();
        flat_folds.provinces[0].folds = Some(("120 m".to_owned(), "0 m".to_owned()));
        assert!(build(flat_folds).is_err(), "fold wavelength 0 m");

        let mut zero_size = def();
        zero_size.deposits = vec![deposit()];
        zero_size.deposits[0].size = ("0 m".to_owned(), "0 m".to_owned());
        assert!(build(zero_size).is_err(), "deposit size 0 m");

        let mut zero_thickness = def();
        zero_thickness.deposits = vec![deposit()];
        zero_thickness.deposits[0].thickness = ("0 m".to_owned(), "0 m".to_owned());
        assert!(build(zero_thickness).is_err(), "deposit thickness 0 m");

        let mut ok_deposit = def();
        ok_deposit.deposits = vec![deposit()];
        assert!(build(ok_deposit).is_ok(), "a sound deposit builds");
    }

    /// A mineral of no density would make every rock's solid density zero, and
    /// `composition` divides by it.
    #[test]
    fn a_mineral_of_no_density_is_refused() {
        let result = RockTable::parse(
            r#"[(name: "quartz", formula: "SiO2", density: "0 kg/m^3", hardness: "11.5 GPa")]"#,
            r##"[(name: "granite", color: "#888888", porosity: 0.01, strength: Some("200 MPa"), surface_modulus: "50 GPa", surface_poisson: 0.25, minerals: [("quartz", 1.0)])]"##,
        );
        assert!(result.is_err(), "density 0 kg/m^3");
    }
}
