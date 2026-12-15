//! A material's strength properties at one temperature, as the structure
//! solver takes them (split from `engineering.rs` for the 400-line limit).

use super::{Material, RateLaw};

/// A material's strength properties at one temperature, as the structure solver takes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Structural {
    /// Young's modulus (Pa).
    pub youngs_modulus: f64,
    /// Shear modulus (Pa).
    pub shear_modulus: f64,
    /// Density (kg/m³).
    pub density: f64,
    /// Yield strength (Pa).
    pub yield_strength: f64,
    /// Ultimate strength (Pa).
    pub ultimate_strength: f64,
    /// Damping.
    pub damping: f64,
    /// Plastic strain at break.
    pub elongation: f64,
    /// Plastic strain where hardening starts.
    pub hardening_start: f64,
    /// Plastic strain at the ultimate strength.
    pub uniform_elongation: f64,
    /// Strain-rate law.
    pub rate: Option<RateLaw>,
}

impl Material {
    /// Its strength properties at temperature `t` (K).
    pub fn structural(&self, t: f64) -> Structural {
        Structural {
            youngs_modulus: self.youngs_modulus.at(t),
            shear_modulus: self.shear_modulus.at(t),
            density: self.density,
            yield_strength: self.yield_strength.at(t),
            ultimate_strength: self.ultimate_strength.at(t),
            damping: self.damping,
            elongation: self.elongation,
            hardening_start: self.hardening_start,
            uniform_elongation: self.uniform_elongation,
            rate: self.rate,
        }
    }
}
