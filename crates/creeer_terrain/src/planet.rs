//! Planet definitions, loaded from RON data files (`data/planets/*.ron`).
//!
//! Every physical quantity in the file is a string with its unit (`"500 km"`), checked for
//! the right dimension when loaded (`creeer_math::units`).

use crate::datum::Datum;
use crate::elevation::{Elevation, Layer, LayerKind, Mask, Octaves};
use crate::geology::Geology;
use creeer_data::Data;
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;
use std::fmt;
use std::sync::Arc;

/// `file` named in a file of directory `dir` (paths in packs are relative to the file).
fn relative(dir: &str, file: &str) -> String {
    if dir.is_empty() {
        file.to_owned()
    } else {
        format!("{dir}/{file}")
    }
}

/// A planet's bulk properties and terrain generator.
#[derive(Debug)]
pub struct Planet {
    /// Display name.
    pub name: String,
    /// World seed.
    pub seed: u64,
    /// Radius of the datum at the poles (m); the equator bulges by the rotation.
    pub radius: f64,
    /// Gravitational parameter μ = G·M (m³/s²), from the surface gravity at the datum.
    pub mu: f64,
    /// Sidereal rotation period (s).
    pub sidereal_day: f64,
    /// Tilt of the rotation axis against the orbit normal (rad).
    pub axial_tilt: f64,
    /// Sea level: the equipotential through the poles at `radius` (`datum.rs`).
    pub datum: Datum,
    /// Surface elevation model (heights above the datum).
    pub elevation: Arc<Elevation>,
    /// Rocks, provinces and ore deposits.
    pub geology: Geology,
    /// Its atmosphere, if it has one (a generated body from a template has none).
    pub atmosphere: Option<crate::air::AtmosphereData>,
    /// Its ocean, if it has one: water up to sea level in every basin.
    pub ocean: Option<crate::sea::OceanData>,
}

impl Planet {
    /// Rotation rate (rad/s).
    pub fn angular_speed(&self) -> f64 {
        std::f64::consts::TAU / self.sidereal_day
    }

    /// Loads planet file `path` of `data` (`"planets/home.ron"`).
    pub fn load(data: &Data, path: &str) -> Result<Self, DataError> {
        Self::load_with(data, path, None)
    }

    /// Loads a planet from a RON file used as a template for a generated body: its bulk
    /// numbers are replaced by `overrides`, and its relief and the wavelengths of its noise
    /// are scaled with the radius, so a 2 km asteroid has the shape of a 100 km one.
    pub fn load_with(
        data: &Data,
        path: &str,
        overrides: Option<&Overrides>,
    ) -> Result<Self, DataError> {
        let origin = || data.origin(path).unwrap_or("?").to_owned();
        let text = data.file(path).map_err(|e| DataError(e.to_string()))?;
        let def: PlanetDef =
            ron::from_str(text).map_err(|e| DataError(format!("{}: {path}: {e}", origin())))?;
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        def.build(data, dir, overrides)
            .map_err(|e| DataError(format!("{}: {path}: {}", origin(), e.0)))
    }
}

/// Bulk numbers of a generated body that replace a template's.
#[derive(Clone, Debug, PartialEq)]
pub struct Overrides {
    /// Name.
    pub name: String,
    /// Seed of its terrain.
    pub seed: u64,
    /// Radius (m).
    pub radius: f64,
    /// Gravitational parameter (m³/s²).
    pub mu: f64,
    /// Sidereal rotation period (s).
    pub sidereal_day: f64,
    /// Axial tilt (rad).
    pub axial_tilt: f64,
}

/// A problem in a data file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataError(pub String);

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DataError {}

/// Reads a quantity field, naming the field in the error.
fn quantity(field: &str, text: &str, dimension: Dimension) -> Result<f64, DataError> {
    parse_as(text, dimension).map_err(|e| DataError(format!("{field}: {e}")))
}

fn positive(field: &str, text: &str, dimension: Dimension) -> Result<f64, DataError> {
    let value = quantity(field, text, dimension)?;
    if value > 0.0 && value.is_finite() {
        Ok(value)
    } else {
        Err(DataError(format!("{field}: {text:?} must be positive")))
    }
}

/// Reads a finite quantity, naming the field (bare `"1e400"` parses to f64 infinity).
fn finite(field: &str, text: &str, dimension: Dimension) -> Result<f64, DataError> {
    let value = quantity(field, text, dimension)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(DataError(format!("{field}: {text:?} must be finite")))
    }
}

/// Refuses a height tile storage cannot hold: tiles store f32, so 1e39 m is infinity there.
#[allow(clippy::cast_possible_truncation)] // the cast itself is the range check
fn fits_tiles(field: &str, value: f64) -> Result<f64, DataError> {
    if value.is_finite() && (value as f32).is_finite() {
        Ok(value)
    } else {
        Err(DataError(format!(
            "{field}: {value} m must be finite and fit f32 tile heights"
        )))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename = "Planet")]
struct PlanetDef {
    name: String,
    seed: u64,
    radius: String,
    surface_gravity: String,
    sidereal_day: String,
    axial_tilt: String,
    geology: String,
    elevation: ElevationDef,
    #[serde(default)]
    atmosphere: Option<crate::air::AtmosphereDef>,
    #[serde(default)]
    ocean: Option<crate::sea::OceanDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ElevationDef {
    continents: OctavesDef,
    /// (continent noise value, height) points.
    curve: Vec<(f64, String)>,
    layers: Vec<LayerDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OctavesDef {
    wavelength: String,
    octaves: u32,
    #[serde(default = "half")]
    gain: f64,
}

fn half() -> f64 {
    0.5
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MaskDef {
    noise: OctavesDef,
    from: f64,
    to: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerDef {
    name: String,
    kind: LayerKind,
    noise: OctavesDef,
    amplitude: String,
    #[serde(default)]
    mask: Option<MaskDef>,
    #[serde(default)]
    land_only: bool,
}

impl OctavesDef {
    fn build(&self, field: &str, scale: f64) -> Result<Octaves, DataError> {
        if !(1..=24).contains(&self.octaves) {
            return Err(DataError(format!("{field}.octaves must be 1..=24")));
        }
        if !(self.gain > 0.0 && self.gain < 1.0) {
            return Err(DataError(format!("{field}.gain must be in (0, 1)")));
        }
        Ok(Octaves {
            wavelength: scale
                * positive(
                    &format!("{field}.wavelength"),
                    &self.wavelength,
                    Dimension::LENGTH,
                )?,
            octaves: self.octaves,
            gain: self.gain,
        })
    }
}

impl PlanetDef {
    /// Builds the planet; `dir` is the directory of its file in the packs (the geology file
    /// is relative to it; minerals and rocks are the packs' tables).
    fn build(
        self,
        data: &Data,
        dir: &str,
        overrides: Option<&Overrides>,
    ) -> Result<Planet, DataError> {
        let template_radius = positive("radius", &self.radius, Dimension::LENGTH)?;
        let g = positive(
            "surface_gravity",
            &self.surface_gravity,
            Dimension::ACCELERATION,
        )?;
        let radius = overrides.map_or(template_radius, |o| o.radius);
        // Heights and wavelengths scale with the radius (1 for a planet's own file).
        let scale = radius / template_radius;
        let mu = overrides.map_or(g * radius * radius, |o| o.mu);
        let seed = overrides.map_or(self.seed, |o| o.seed);
        let e = self.elevation;
        let mut curve = Vec::with_capacity(e.curve.len());
        for (i, (x, h)) in e.curve.iter().enumerate() {
            let field = format!("elevation.curve[{i}]");
            let h = fits_tiles(&field, scale * quantity(&field, h, Dimension::LENGTH)?)?;
            if !(0.0..=1.0).contains(x) || curve.last().is_some_and(|&(last, _)| *x <= last) {
                return Err(DataError(
                    "elevation.curve: surface fractions must ascend within 0..=1".into(),
                ));
            }
            curve.push((*x, h));
        }
        if curve.len() < 2 {
            return Err(DataError("elevation.curve needs two points".into()));
        }
        let mut layers = Vec::with_capacity(e.layers.len());
        for l in &e.layers {
            let field = format!("elevation.layers[{}]", l.name);
            let mask = match &l.mask {
                Some(m) if 0.0 <= m.from && m.from < m.to && m.to <= 1.0 => Some(Mask {
                    noise: m.noise.build(&format!("{field}.mask"), scale)?,
                    from: m.from,
                    to: m.to,
                }),
                Some(_) => {
                    return Err(DataError(format!(
                        "{field}.mask: need 0 <= from < to <= 1 (surface fractions)"
                    )));
                }
                None => None,
            };
            let amplitude_field = format!("{field}.amplitude");
            let amplitude = fits_tiles(
                &amplitude_field,
                scale * positive(&amplitude_field, &l.amplitude, Dimension::LENGTH)?,
            )?;
            layers.push(Layer {
                name: l.name.clone(),
                kind: l.kind,
                noise: l.noise.build(&field, scale)?,
                amplitude,
                mask,
                land_only: l.land_only,
            });
        }
        let continents = e.continents.build("elevation.continents", scale)?;
        let elevation = Arc::new(Elevation::new(radius, seed, continents, curve, layers));
        #[allow(clippy::cast_possible_truncation)] // tile heights are f32: bounds must survive it
        let fits = (elevation.max_height() as f32).is_finite()
            && (elevation.min_height() as f32).is_finite();
        if !fits {
            return Err(DataError(
                "elevation: heights must fit f32 tile storage".into(),
            ));
        }
        let sidereal_day = match overrides {
            Some(o) => o.sidereal_day,
            None => positive("sidereal_day", &self.sidereal_day, Dimension::TIME)?,
        };
        let datum = Datum {
            polar_radius: radius,
            mu,
            omega: std::f64::consts::TAU / sidereal_day,
        };
        let atmosphere = match (&self.atmosphere, overrides) {
            (Some(a), None) => Some(a.build()?),
            _ => None,
        };
        let ocean = match (&self.ocean, overrides) {
            (Some(o), None) => Some(o.build()?),
            _ => None,
        };
        Ok(Planet {
            atmosphere,
            ocean,
            datum,
            name: overrides.map_or(self.name, |o| o.name.clone()),
            seed,
            radius,
            mu,
            sidereal_day,
            axial_tilt: match overrides {
                Some(o) => o.axial_tilt,
                None => finite("axial_tilt", &self.axial_tilt, Dimension::NONE)?,
            },
            geology: Geology::load(
                data,
                &relative(dir, &self.geology),
                Arc::clone(&elevation),
                datum,
                seed,
            )?,
            elevation,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_data::Data;
    /// Loads shipped home with replacements applied, through the same `Planet::load`.
    fn modified(replacements: &[(&str, &str)]) -> Result<Planet, DataError> {
        let mut pack = Data::base().packs()[0].clone();
        let mut text = pack.files["planets/home.ron"].clone();
        for (from, to) in replacements {
            assert!(text.contains(from), "shipped home.ron lacks {from:?}");
            text = text.replacen(from, to, 1);
        }
        pack.files.insert("planets/home.ron".into(), text);
        let data = Data::from_packs(pack, Vec::new()).expect("one pack");
        Planet::load(&data, "planets/home.ron")
    }

    fn refused(replacements: &[(&str, &str)], field: &str) {
        let err = modified(replacements).expect_err("an infinite quantity must be refused");
        assert!(err.0.contains(field), "error {err} does not name {field}");
    }

    /// Audit m3: infinite quantities must be refused at load, naming the field.
    #[test]
    fn infinite_pack_quantities_are_refused_at_load() {
        refused(&[("\"1500 m\"", "\"1e400 m\"")], "elevation.curve[7]");
        refused(
            &[("\"1025.97 kg/m^3\"", "\"1e400 kg/m^3\"")],
            "ocean.density",
        );
        refused(
            &[("\"101325 Pa\"", "\"1e400 Pa\"")],
            "atmosphere.surface_pressure",
        );
    }

    #[test]
    fn tilt_and_f32_overflowing_heights_are_refused_at_load() {
        refused(&[("\"23.5 deg\"", "\"1e400\"")], "axial_tilt");
        // 1e39 m is a finite f64, but tile heights are stored as f32: there it is infinity.
        refused(&[("\"1500 m\"", "\"1e39 m\"")], "elevation.curve[7]");
    }

    #[test]
    fn shipped_planet_packs_load_under_the_finite_guards() {
        for path in [
            "planets/home.ron",
            "planets/rocky.ron",
            "planets/moon.ron",
            "planets/asteroid.ron",
        ] {
            Planet::load(&Data::base(), path).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
    }
}
