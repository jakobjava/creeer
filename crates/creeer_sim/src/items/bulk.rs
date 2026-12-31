//! Loose-matter construction and mixing helpers (split from `items.rs` for the
//! 400-line rule; W3-5 / G3.2).

use super::{Bulk, kit::Densities};
use creeer_materials::Material;
use creeer_math::det;
use creeer_thermal::Enthalpy;

/// Standard outdoor ground/chip temperature (K): 15 °C (ISA sea-level mean).
/// Distinct from [`crate::heat_state::AMBIENT_K`] (293.15 K, thermal room ref).
pub const OUTDOOR_TEMP_K: f64 = 288.15;

/// The angle a heap of loose matter stands at (rad): 35°, dry sand and gravel's angle of repose.
pub const REPOSE: f64 = 0.61;
/// A heap has no point: what tops it is a few grains side by side, so many across from its middle.
const TOPPED: f64 = 4.5;
/// And at most this share of the foot it would have if it were pointed.
const TOP_MOST: f64 = 0.6;

/// How a heap stands: its foot's and its flat top's radius, and its height (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mound {
    pub foot: f64,
    pub top: f64,
    pub high: f64,
}

impl Mound {
    /// A heap of `volume` (m³) with its gaps, of grains `grain` (m): a cone at its angle of
    /// repose, level at the top over a few of its grains.
    pub fn of(volume: f64, grain: f64) -> Self {
        let tan = det::tan(REPOSE);
        // Pointed: V = π·R³·tan/3. Topped at radius a: V = π·(R³ − a³)·tan/3.
        let cubed = 3.0 * volume.max(0.0) / (std::f64::consts::PI * tan);
        let top = (TOPPED * grain).min(TOP_MOST * det::cbrt(cubed)).max(0.0);
        let foot = det::cbrt(cubed + top * top * top);
        Self {
            foot,
            top,
            high: (foot - top) * tan,
        }
    }

    /// How high over its foot its centre of mass is (m).
    pub fn middle(&self) -> f64 {
        let (r, a) = (self.foot, self.top);
        let all = r * r + r * a + a * a;
        if all <= 0.0 {
            return 0.0;
        }
        0.25 * self.high * (r * r + 2.0 * r * a + 3.0 * a * a) / all
    }
}

impl Bulk {
    /// How it stands heaped.
    pub fn mound(&self) -> Mound {
        Mound::of(self.volume(), self.grain)
    }

    /// `mass` kg of `material` at `temperature_k` (K), as one bulk: its
    /// specific heat read from the material row at that temperature, its
    /// composition the single material. The packed density is the row's solid
    /// density (no void fraction until a pack states one, G3.2 step 2+), and
    /// the grain size 0 until the caller knows it (set it after). The one
    /// constructor for new bulk; hand-built literals keep their values.
    pub fn of(material: &Material, mass: f64, temperature_k: f64) -> Self {
        // The solid fraction its temperature implies on the material's own
        // melting curve: cold matter is all solid, matter above its liquidus
        // all liquid, and in between the enthalpy curve's linear share.
        let enthalpy = Enthalpy::new(&material.specific_heat, material.melting);
        Self {
            mass,
            composition: vec![(material.id.clone(), 1.0)],
            temperature: temperature_k,
            specific_heat: material.specific_heat.at(temperature_k),
            grain: 0.0,
            bulk_density: material.density,
            phase_fraction_solid: enthalpy.fraction_solid(enthalpy.at(temperature_k)),
        }
    }

    /// Looks up `material` in `densities` (engineering material row first, then
    /// geology rock) and builds a single-material [`Bulk`] at `temperature_k`.
    ///
    /// Engineering materials read their full row (`density`, `specific_heat`
    /// curve at `temperature_k`, and melting-curve solid fraction) via
    /// [`Self::of`]. Terrain rocks without an engineering row take their
    /// geology density and `rock_specific_heat` (J/(kg·K)) as solid matter.
    ///
    /// Returns `None` when `mass` or `temperature_k` is non-positive or
    /// non-finite, or when `material` is unknown to `densities`.
    pub fn from_densities(
        material: &str,
        mass: f64,
        temperature_k: f64,
        densities: &Densities,
        rock_specific_heat: f64,
    ) -> Option<Self> {
        if !(mass.is_finite() && mass > 0.0 && temperature_k.is_finite() && temperature_k > 0.0) {
            return None;
        }
        if let Some(row) = densities.material(material) {
            return Some(Self::of(row, mass, temperature_k));
        }
        let density = densities.of(material)?;
        if !(density.is_finite()
            && density > 0.0
            && rock_specific_heat.is_finite()
            && rock_specific_heat > 0.0)
        {
            return None;
        }
        Some(Self {
            mass,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: temperature_k,
            specific_heat: rock_specific_heat,
            grain: 0.0,
            bulk_density: density,
            phase_fraction_solid: 1.0,
        })
    }

    /// Convenience wrapper over [`Self::from_densities`] at [`OUTDOOR_TEMP_K`].
    pub fn from_densities_outdoor(
        material: &str,
        mass: f64,
        densities: &Densities,
        rock_specific_heat: f64,
    ) -> Option<Self> {
        Self::from_densities(
            material,
            mass,
            OUTDOOR_TEMP_K,
            densities,
            rock_specific_heat,
        )
    }

    /// Builds a composition bulk from explicit `(name, fraction)` pairs, solid
    /// density (kg/m³), temperature (K), specific heat (J/(kg·K)), mean grain
    /// size (m), and loose-packing factor in `(0, 1]`. Returns `None` for
    /// non-positive or non-finite physical parameters.
    pub fn of_composition(
        composition: &[(String, f64)],
        mass: f64,
        solid_density: f64,
        temperature_k: f64,
        specific_heat: f64,
        grain: f64,
        packing: f64,
    ) -> Option<Self> {
        if !(mass.is_finite()
            && mass > 0.0
            && solid_density.is_finite()
            && solid_density > 0.0
            && temperature_k.is_finite()
            && temperature_k > 0.0
            && specific_heat.is_finite()
            && specific_heat > 0.0
            && grain.is_finite()
            && grain >= 0.0
            && packing.is_finite()
            && packing > 0.0
            && packing <= 1.0)
        {
            return None;
        }
        Some(Self {
            mass,
            composition: composition.to_vec(),
            temperature: temperature_k,
            specific_heat,
            grain,
            bulk_density: solid_density * packing,
            phase_fraction_solid: 1.0,
        })
    }

    /// Sets the mean grain size (m).
    #[must_use]
    pub fn with_grain(mut self, grain: f64) -> Self {
        self.grain = grain;
        self
    }

    /// Scales `bulk_density` by a loose-packing fraction in `(0, 1]`.
    #[must_use]
    pub fn with_packing(mut self, packing: f64) -> Self {
        if packing.is_finite() && packing > 0.0 && packing <= 1.0 {
            self.bulk_density *= packing;
        }
        self
    }

    /// Its volume, the voids included (m³).
    pub fn volume(&self) -> f64 {
        self.mass / self.bulk_density
    }

    /// `mass` (kg, at most all of it) taken out as a bulk of its own, of the same matter: what is
    /// left keeps the rest exactly.
    pub fn split(&mut self, mass: f64) -> Self {
        let taken = mass.clamp(0.0, self.mass);
        self.mass -= taken;
        Self {
            mass: taken,
            ..self.clone()
        }
    }

    /// `other` mixed in: mass and each species' mass conserved exactly, and the heat (the
    /// temperature from the heat capacities); the volumes add, so the bulk density follows.
    pub fn merge(&mut self, other: &Self) {
        let mass = self.mass + other.mass;
        if mass <= 0.0 {
            return;
        }
        let (a, b) = (self.mass, other.mass);
        let mut composition: Vec<(String, f64)> = Vec::new();
        for (part, m) in [(&self.composition, a), (&other.composition, b)] {
            for (name, f) in part {
                match composition.iter_mut().find(|(n, _)| n == name) {
                    Some((_, x)) => *x += f * m,
                    None => composition.push((name.clone(), f * m)),
                }
            }
        }
        for (_, x) in &mut composition {
            *x /= mass;
        }
        let (ca, cb) = (a * self.specific_heat, b * other.specific_heat);
        self.temperature = (ca * self.temperature + cb * other.temperature) / (ca + cb);
        self.specific_heat = (ca + cb) / mass;
        self.grain = (a * self.grain + b * other.grain) / mass;
        // The solid share mass-weights like every other extensive quantity:
        // liquid poured onto solid is partly molten matter, neither's phase.
        self.phase_fraction_solid =
            (a * self.phase_fraction_solid + b * other.phase_fraction_solid) / mass;
        self.bulk_density = mass / (self.volume() + other.volume());
        self.mass = mass;
        self.composition = composition;
    }
}

#[cfg(test)]
#[path = "bulk_tests.rs"]
mod tests;
