//! Fluid presets as pack data (LAWS law 2, audit row 57): the liquids and gases a
//! pipe network can carry, stated in `data/fluids/presets.ron`. A new fluid is a new
//! row there — its own density, viscosity and temperature — and flows with those
//! numbers and no code change. Rows load from the shipped reference text
//! ([`FluidPresets::reference`], the `MaterialTable::reference` pattern), so this
//! crate gains no pack-loading dependency; reading a pack's own rows through
//! `creeer_data` is deferred (ADR-00XX; `docs/future-improvements.md`, Fluids).

use super::Liquid;
use super::gas::Gas;
use serde::Deserialize;

/// The reference data shipped with the game (the base pack's, compiled in for tests,
/// benches and world building; a test keeps the numbers whole).
const REFERENCE: &str = include_str!("../../../../data/fluids/presets.ron");

/// One liquid row: density (kg/m3), dynamic viscosity (Pa s), temperature (K).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LiquidDef {
    id: String,
    density: f64,
    viscosity: f64,
    temperature: f64,
}

/// One gas row: molar mass (kg/mol), dynamic viscosity (Pa s), temperature (K).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GasDef {
    id: String,
    molar_mass: f64,
    viscosity: f64,
    temperature: f64,
}

/// A presets file: its liquid rows and its gas rows.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetsDef {
    liquids: Vec<LiquidDef>,
    gases: Vec<GasDef>,
}

/// Every stated fluid preset, by id.
#[derive(Clone, Debug, Default)]
pub struct FluidPresets {
    liquids: Vec<(String, Liquid)>,
    gases: Vec<(String, Gas)>,
}

/// A stated value must be positive and finite: a zero viscosity would divide by
/// zero in a pipe's Reynolds number, and a non-positive density, molar mass or
/// temperature is no fluid at all.
fn stated(id: &str, field: &str, value: f64) -> Result<(), String> {
    if value > 0.0 && value.is_finite() {
        Ok(())
    } else {
        Err(format!(
            "fluid preset {id}: {field} must be positive and finite, not {value}"
        ))
    }
}

impl FluidPresets {
    /// Reads a presets file.
    ///
    /// # Errors
    /// If it does not parse, a stated value is not positive and finite, or an id
    /// repeats.
    pub fn parse(text: &str) -> Result<Self, String> {
        let defs: PresetsDef = ron::from_str(text).map_err(|e| format!("fluid presets: {e}"))?;
        let mut table = Self::default();
        for def in defs.liquids {
            stated(&def.id, "density", def.density)?;
            stated(&def.id, "viscosity", def.viscosity)?;
            stated(&def.id, "temperature", def.temperature)?;
            if table.liquid(&def.id).is_some() || table.gas(&def.id).is_some() {
                return Err(format!("fluid preset {} defined twice", def.id));
            }
            table.liquids.push((
                def.id,
                Liquid {
                    density: def.density,
                    viscosity: def.viscosity,
                    temperature: def.temperature,
                },
            ));
        }
        for def in defs.gases {
            stated(&def.id, "molar_mass", def.molar_mass)?;
            stated(&def.id, "viscosity", def.viscosity)?;
            stated(&def.id, "temperature", def.temperature)?;
            if table.liquid(&def.id).is_some() || table.gas(&def.id).is_some() {
                return Err(format!("fluid preset {} defined twice", def.id));
            }
            table.gases.push((
                def.id,
                Gas {
                    molar_mass: def.molar_mass,
                    viscosity: def.viscosity,
                    temperature: def.temperature,
                },
            ));
        }
        Ok(table)
    }

    /// The presets the game ships with.
    ///
    /// # Panics
    /// If the shipped data is broken (a test keeps it whole).
    pub fn reference() -> Self {
        Self::parse(REFERENCE).expect("the shipped fluid presets parse")
    }

    /// The liquid `id`, if stated.
    pub fn liquid(&self, id: &str) -> Option<Liquid> {
        self.liquids
            .iter()
            .find(|(name, _)| name == id)
            .map(|(_, liquid)| *liquid)
    }

    /// The gas `id`, if stated.
    pub fn gas(&self, id: &str) -> Option<Gas> {
        self.gases
            .iter()
            .find(|(name, _)| name == id)
            .map(|(_, gas)| *gas)
    }
}
