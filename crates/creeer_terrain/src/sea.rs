//! A planet's ocean as its data file gives it: the water that fills every basin up to the
//! datum (sea level, the equipotential of its rotating field), and the water's density,
//! viscosity, speed of sound and temperature. What floats in it is `creeer_sim::sea`'s.

use crate::planet::DataError;
use creeer_math::units::{Dimension, parse_as};
use serde::Deserialize;

/// An ocean's data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OceanData {
    /// Density (kg/m³), dynamic viscosity (Pa·s), speed of sound (m/s), temperature (K).
    pub density: f64,
    pub viscosity: f64,
    pub sound: f64,
    pub temperature: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OceanDef {
    density: String,
    viscosity: String,
    sound: String,
    temperature: String,
}

impl OceanDef {
    pub(crate) fn build(&self) -> Result<OceanData, DataError> {
        // `v > 0` alone let +infinity through (`"1e400 kg/m^3"` parses to it): a field
        // must be finite as well as positive, as `planet.rs::positive` requires.
        let field = |name: &str, text: &str, dimension| match parse_as(text, dimension) {
            Ok(v) if v > 0.0 && v.is_finite() => Ok(v),
            Ok(_) => Err(DataError(format!(
                "ocean.{name}: {text:?} must be finite and positive"
            ))),
            Err(e) => Err(DataError(format!("ocean.{name}: {e}"))),
        };
        Ok(OceanData {
            density: field("density", &self.density, Dimension::DENSITY)?,
            viscosity: field(
                "viscosity",
                &self.viscosity,
                Dimension::PRESSURE.mul(Dimension::TIME),
            )?,
            sound: field("sound", &self.sound, Dimension::VELOCITY)?,
            temperature: field("temperature", &self.temperature, Dimension::TEMPERATURE)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::OceanDef;

    fn valid() -> OceanDef {
        OceanDef {
            density: "1025.97 kg/m^3".into(),
            viscosity: "1.22e-3 Pa*s".into(),
            sound: "1506.7 m/s".into(),
            temperature: "288.15 K".into(),
        }
    }

    fn refused(def: &OceanDef, field: &str) {
        let err = def
            .build()
            .expect_err("an infinite quantity must be refused");
        assert!(err.0.contains(field), "error {err} does not name {field}");
    }

    /// Audit m3 (ocean): each of the four values must refuse infinity at load, naming
    /// the field; `v > 0` alone let `+inf` through.
    #[test]
    fn infinite_ocean_quantities_are_refused_at_load() {
        let mut def = valid();
        def.density = "1e400 kg/m^3".into();
        refused(&def, "ocean.density");
        let mut def = valid();
        def.viscosity = "1e400 Pa*s".into();
        refused(&def, "ocean.viscosity");
        let mut def = valid();
        def.sound = "1e400 m/s".into();
        refused(&def, "ocean.sound");
        let mut def = valid();
        def.temperature = "1e400 K".into();
        refused(&def, "ocean.temperature");
    }
}
