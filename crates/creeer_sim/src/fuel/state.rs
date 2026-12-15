//! A fuel lump's exact continuation state (fire step 9): every book
//! the step path carries, so a lump saved mid-burn resumes bit for
//! bit. [`SolidHeat`] alone cannot rebuild it: ash has separated,
//! the yield severity peak and the telescoping books (converted,
//! pyro-produced, pyro-oxidised, char reference) are history, and
//! the held sensible enthalpy is the state the temperature follows
//! from. The enthalpy curve itself is row data, rebuilt from the
//! material at restore; everything else here is matter history.
//! Units kg, J, K, s as in the parent module.

use super::FuelLump;
use creeer_materials::Material;
use creeer_math::codec::{Decode, DecodeError, Encode, Reader, Writer};
use creeer_thermal::Enthalpy;
use std::sync::Arc;

/// The exact state of one [`FuelLump`] (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuelState {
    pub virgin_kg: f64,
    pub water_kg: f64,
    pub char_kg: f64,
    pub ash_kg: f64,
    /// Sensible enthalpy held (J from 20 degC, row curve).
    pub heat_j: f64,
    pub temp_k: f64,
    pub peak_k: f64,
    /// Virgin dry mass consumed since construction (kg).
    pub converted_kg: f64,
    /// Net char produced by pyrolysis so far (kg).
    pub pyro_produced_kg: f64,
    /// Of the oxidised char, how much was pyrolysis-born (kg).
    pub pyro_oxidised_kg: f64,
    /// Char inventory the oxidation conversion refers to (kg).
    pub char_ref_kg: f64,
    /// Equivalent outer radius of the char particle (m).
    pub radius_m: f64,
}

impl FuelLump {
    /// This lump's exact continuation state.
    pub fn state(&self) -> FuelState {
        FuelState {
            virgin_kg: self.virgin_kg,
            water_kg: self.water_kg,
            char_kg: self.char_kg,
            ash_kg: self.ash_kg,
            heat_j: self.heat_j,
            temp_k: self.temp_k,
            peak_k: self.peak_k,
            converted_kg: self.converted_kg,
            pyro_produced_kg: self.pyro_produced_kg,
            pyro_oxidised_kg: self.pyro_oxidised_kg,
            char_ref_kg: self.char_ref_kg,
            radius_m: self.radius_m,
        }
    }

    /// The lump of `state` in `material` (its enthalpy curve rebuilt
    /// from the row; every book taken exactly as saved).
    pub fn from_state(state: FuelState, material: &Material) -> Self {
        assert!(
            material.reaction.is_some(),
            "a fuel lump needs a reaction row"
        );
        assert!(state.valid(), "a restored fuel lump needs valid matter");
        let enthalpy = Arc::new(Enthalpy::new(&material.specific_heat, material.melting));
        let h_lo_j_kg = enthalpy.at(super::step::RETARGET_T_MIN_K);
        let h_hi_j_kg = enthalpy.at(super::step::RETARGET_T_MAX_K);
        Self {
            virgin_kg: state.virgin_kg,
            water_kg: state.water_kg,
            char_kg: state.char_kg,
            ash_kg: state.ash_kg,
            heat_j: state.heat_j,
            temp_k: state.temp_k,
            peak_k: state.peak_k,
            converted_kg: state.converted_kg,
            pyro_produced_kg: state.pyro_produced_kg,
            pyro_oxidised_kg: state.pyro_oxidised_kg,
            char_ref_kg: state.char_ref_kg,
            radius_m: state.radius_m,
            enthalpy,
            h_lo_j_kg,
            h_hi_j_kg,
        }
    }
}

impl FuelState {
    /// Whether every book is finite and physical (a codec trusts nothing).
    pub fn valid(&self) -> bool {
        let masses = [
            self.virgin_kg,
            self.water_kg,
            self.char_kg,
            self.ash_kg,
            self.converted_kg,
            self.pyro_produced_kg,
            self.pyro_oxidised_kg,
            self.char_ref_kg,
        ];
        masses.iter().all(|m| m.is_finite() && *m >= 0.0)
            && self.heat_j.is_finite()
            && self.temp_k.is_finite()
            && self.temp_k > 0.0
            && self.peak_k.is_finite()
            && self.peak_k > 0.0
            && self.radius_m.is_finite()
            && self.radius_m > 0.0
    }
}

impl Encode for FuelState {
    fn encode(&self, w: &mut Writer) {
        for v in [
            self.virgin_kg,
            self.water_kg,
            self.char_kg,
            self.ash_kg,
            self.heat_j,
            self.temp_k,
            self.peak_k,
            self.converted_kg,
            self.pyro_produced_kg,
            self.pyro_oxidised_kg,
            self.char_ref_kg,
            self.radius_m,
        ] {
            w.f64(v);
        }
    }
}

impl Decode for FuelState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let mut v = [0.0f64; 12];
        for slot in &mut v {
            *slot = r.finite()?;
        }
        let state = Self {
            virgin_kg: v[0],
            water_kg: v[1],
            char_kg: v[2],
            ash_kg: v[3],
            heat_j: v[4],
            temp_k: v[5],
            peak_k: v[6],
            converted_kg: v[7],
            pyro_produced_kg: v[8],
            pyro_oxidised_kg: v[9],
            char_ref_kg: v[10],
            radius_m: v[11],
        };
        if !state.valid() {
            return Err(r.error("fuel state out of range"));
        }
        Ok(state)
    }
}
