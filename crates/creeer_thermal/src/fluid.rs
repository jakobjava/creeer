//! The fluids parts exchange heat with by convection, and their properties against
//! temperature (and, for gases, pressure). The properties are pack data
//! (`data/thermal/fluids.ron`, loaded as a [`crate::FluidTable`]): a gas states its
//! molar mass, a property table against temperature, the table's column scales and
//! its beyond-the-table rules (Sutherland extrapolation for viscosity and
//! conductivity, a hot specific-heat table beyond the last point); a liquid states
//! its table and column scales, held at the table's ends. A new fluid is a new
//! data row — see [`FluidDef::check`] for what a row must state to load.
//!
//! Shipped rows: dry air (density from the ideal-gas law; viscosity, conductivity
//! and specific heat from Incropera's Table A.4, 100–1000 K; beyond it Sutherland's
//! laws, White, *Viscous Fluid Flow*, ±2 % to 1900 K, and the specific heat of
//! undissociated air from the JANAF tables) and liquid water at 1 atm
//! (Incropera's Table A.6, saturated water): below 4 °C it expands as it cools
//! (its expansion coefficient is negative in the data), so buoyancy turns over.

use creeer_math::det;
use serde::Deserialize;
use std::sync::Arc;

/// The gas constant (J/(mol·K)).
pub const R: f64 = 8.314_462_618;

/// One fluid row: everything the convection correlations take from the fluid
/// around a surface, in the units the file header states. The enum is the serde
/// schema on a row's `kind` (`FluidTable` reads it); the same values drive
/// [`FluidDef::at`], so an invented row convects with its stated numbers and no
/// code change.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum FluidDef {
    /// A gas: density from the ideal-gas law with `molar_mass_kg_mol`; `points`
    /// are (T K, μ raw, k raw, cp J/(kg·K)) with μ = raw·`mu_scale` Pa·s and
    /// k = raw·`k_scale` W/(m·K); beyond the points' ends μ and k follow
    /// Sutherland's laws with the stated S constants (K), interpolated in the
    /// table inside it; cp beyond the last point follows `hot_cp_points`
    /// ((T K, cp J/(kg·K)), held at the ends), inside it the table's cp.
    Gas {
        /// Molar mass (kg/mol).
        molar_mass_kg_mol: f64,
        /// (T K, μ raw, k raw, cp J/(kg·K)), temperatures rising.
        points: Vec<(f64, f64, f64, f64)>,
        /// Pa·s per unit of the table's μ column.
        mu_scale: f64,
        /// W/(m·K) per unit of the table's k column.
        k_scale: f64,
        /// Sutherland's S for viscosity (K).
        sutherland_mu_s_k: f64,
        /// Sutherland's S for conductivity (K).
        sutherland_k_s_k: f64,
        /// (T K, cp J/(kg·K)) beyond the table, temperatures rising.
        hot_cp_points: Vec<(f64, f64)>,
    },
    /// A liquid: `points` are (T K, ρ kg/m³, cp J/(kg·K), μ raw, k raw, β raw)
    /// with μ = raw·`mu_scale` Pa·s, k = raw·`k_scale` W/(m·K) and the expansion
    /// coefficient β = raw·`beta_scale` 1/K (negative below 4 °C for water);
    /// held at the table's ends.
    Liquid {
        /// (T K, ρ kg/m³, cp J/(kg·K), μ raw, k raw, β raw), temperatures rising.
        points: Vec<(f64, f64, f64, f64, f64, f64)>,
        /// Pa·s per unit of the table's μ column.
        mu_scale: f64,
        /// W/(m·K) per unit of the table's k column.
        k_scale: f64,
        /// 1/K per unit of the table's β column.
        beta_scale: f64,
    },
}

impl FluidDef {
    /// Its properties at temperature `t` (K) and pressure `p` (Pa; liquids take
    /// none — pressure is accepted so callers need not branch on kind).
    ///
    /// # Panics
    /// If the definition was never validated ([`FluidDef::check`]) and states no
    /// points. Definitions loaded through [`crate::FluidTable`] are checked.
    pub fn at(&self, t: f64, p: f64) -> Fluid {
        match self {
            Self::Gas {
                molar_mass_kg_mol,
                points,
                mu_scale,
                k_scale,
                sutherland_mu_s_k,
                sutherland_k_s_k,
                hot_cp_points,
            } => {
                let (lo, hi) = (points[0], points[points.len() - 1]);
                // Beyond the table, Sutherland's laws carry its end values on.
                let (viscosity, conductivity) = if t < lo.0 {
                    (
                        lo.1 * mu_scale * sutherland(t, lo.0, *sutherland_mu_s_k),
                        lo.2 * k_scale * sutherland(t, lo.0, *sutherland_k_s_k),
                    )
                } else if t > hi.0 {
                    (
                        hi.1 * mu_scale * sutherland(t, hi.0, *sutherland_mu_s_k),
                        hi.2 * k_scale * sutherland(t, hi.0, *sutherland_k_s_k),
                    )
                } else {
                    (
                        interpolate(points, |r| r.0, |r| r.1, t) * mu_scale,
                        interpolate(points, |r| r.0, |r| r.2, t) * k_scale,
                    )
                };
                let specific_heat = if t > hi.0 {
                    interpolate(hot_cp_points, |r| r.0, |r| r.1, t)
                } else {
                    interpolate(points, |r| r.0, |r| r.3, t)
                };
                Fluid {
                    density: p * molar_mass_kg_mol / (R * t),
                    viscosity,
                    conductivity,
                    specific_heat,
                    expansion: 1.0 / t,
                }
            }
            Self::Liquid {
                points,
                mu_scale,
                k_scale,
                beta_scale,
            } => Fluid {
                density: interpolate(points, |r| r.0, |r| r.1, t),
                specific_heat: interpolate(points, |r| r.0, |r| r.2, t),
                viscosity: interpolate(points, |r| r.0, |r| r.3, t) * mu_scale,
                conductivity: interpolate(points, |r| r.0, |r| r.4, t) * k_scale,
                expansion: interpolate(points, |r| r.0, |r| r.5, t) * beta_scale,
            },
        }
    }

    /// Whether this row states everything load requires: positive scales and
    /// (for a gas) molar mass and Sutherland constants, non-empty points with
    /// strictly rising positive temperatures, and — for a gas — non-empty hot
    /// specific-heat points. A row missing any of it is a load error; nothing
    /// is clamped or defaulted.
    ///
    /// # Errors
    /// Names the fluid `id` and the offending field.
    pub fn check(&self, id: &str) -> Result<(), String> {
        match self {
            Self::Gas {
                molar_mass_kg_mol,
                points,
                mu_scale,
                k_scale,
                sutherland_mu_s_k,
                sutherland_k_s_k,
                hot_cp_points,
            } => {
                positive(id, "molar_mass_kg_mol", *molar_mass_kg_mol)?;
                positive(id, "mu_scale", *mu_scale)?;
                positive(id, "k_scale", *k_scale)?;
                positive(id, "sutherland_mu_s_k", *sutherland_mu_s_k)?;
                positive(id, "sutherland_k_s_k", *sutherland_k_s_k)?;
                if points.is_empty() {
                    return Err(format!("fluid {id}: a gas states no points"));
                }
                for row in points {
                    positive(id, "point temperature (K)", row.0)?;
                    positive(id, "point mu (Pa s, scaled)", row.1)?;
                    positive(id, "point k (W/(m K), scaled)", row.2)?;
                    positive(id, "point cp (J/(kg K))", row.3)?;
                }
                rising(id, "points", points.iter().map(|r| r.0))?;
                if hot_cp_points.is_empty() {
                    return Err(format!(
                        "fluid {id}: a gas states no hot_cp_points; beyond-table \
                         specific heat would be a silent clamp"
                    ));
                }
                for row in hot_cp_points {
                    positive(id, "hot_cp_points temperature (K)", row.0)?;
                    positive(id, "hot_cp_points cp (J/(kg K))", row.1)?;
                }
                rising(id, "hot_cp_points", hot_cp_points.iter().map(|r| r.0))?;
                Ok(())
            }
            Self::Liquid {
                points,
                mu_scale,
                k_scale,
                beta_scale,
            } => {
                positive(id, "mu_scale", *mu_scale)?;
                positive(id, "k_scale", *k_scale)?;
                positive(id, "beta_scale", *beta_scale)?;
                if points.is_empty() {
                    return Err(format!("fluid {id}: a liquid states no points"));
                }
                for row in points {
                    positive(id, "point temperature (K)", row.0)?;
                    positive(id, "point density (kg/m3)", row.1)?;
                    positive(id, "point cp (J/(kg K))", row.2)?;
                    positive(id, "point mu (Pa s, scaled)", row.3)?;
                    positive(id, "point k (W/(m K), scaled)", row.4)?;
                    finite(id, "point beta (1/K, scaled)", row.5)?;
                }
                rising(id, "points", points.iter().map(|r| r.0))?;
                Ok(())
            }
        }
    }
}

/// `value` must be positive and finite.
fn positive(id: &str, field: &str, value: f64) -> Result<(), String> {
    if value > 0.0 && value.is_finite() {
        Ok(())
    } else {
        Err(format!(
            "fluid {id}: {field} must be positive and finite, not {value}"
        ))
    }
}

/// `value` must be finite (a sign is physical data, as water's β is below 4 °C).
fn finite(id: &str, field: &str, value: f64) -> Result<(), String> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(format!("fluid {id}: {field} must be finite, not {value}"))
    }
}

/// `temps` must strictly rise: equal or falling temperatures would divide by
/// zero (or run backwards) in the interpolation.
fn rising(id: &str, field: &str, temps: impl Iterator<Item = f64>) -> Result<(), String> {
    let mut prev: Option<f64> = None;
    for t in temps {
        if prev.is_some_and(|p| t.partial_cmp(&p) != Some(std::cmp::Ordering::Greater)) {
            return Err(format!(
                "fluid {id}: {field} temperatures must strictly increase"
            ));
        }
        prev = Some(t);
    }
    Ok(())
}

/// Sutherland's law, (T/T0)^(3/2)·(T0 + S)/(T + S).
fn sutherland(t: f64, t0: f64, s: f64) -> f64 {
    det::pow(t / t0, 1.5) * (t0 + s) / (t + s)
}

/// Interpolates column `f` of rows `rows` at `t`, held at the ends.
fn interpolate<R: Copy>(rows: &[R], key: impl Fn(R) -> f64, f: impl Fn(R) -> f64, t: f64) -> f64 {
    let k = rows.partition_point(|&r| key(r) <= t);
    match k {
        0 => f(rows[0]),
        k if k == rows.len() => f(rows[rows.len() - 1]),
        k => {
            let (a, b) = (rows[k - 1], rows[k]);
            f(a) + (f(b) - f(a)) * (t - key(a)) / (key(b) - key(a))
        }
    }
}

/// The fluid around a surface: a row of a [`crate::FluidTable`] by id, holding
/// the row's definition (shared, so a link clones a pointer, not a table).
/// Obtained from the table that loaded the row — [`crate::FluidTable::medium`]
/// for a pack's fluids, [`Medium::air`] / [`Medium::water`] for the shipped
/// still-air and still-water rows every current caller convects into.
#[derive(Clone, Debug, PartialEq)]
pub struct Medium {
    id: String,
    def: Arc<FluidDef>,
}

impl Medium {
    pub(crate) fn new(id: String, def: Arc<FluidDef>) -> Self {
        Self { id, def }
    }

    /// The shipped dry-air row (`"air"` in the reference table).
    ///
    /// # Panics
    /// If the shipped data is broken (a test keeps it whole).
    pub fn air() -> Self {
        crate::fluid_table::reference_medium("air")
    }

    /// The shipped liquid-water row (`"water"` in the reference table).
    ///
    /// # Panics
    /// If the shipped data is broken (a test keeps it whole).
    pub fn water() -> Self {
        crate::fluid_table::reference_medium("water")
    }

    /// This medium's pack id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The row this medium carries.
    pub fn definition(&self) -> &FluidDef {
        &self.def
    }

    /// Its properties at temperature `t` (K) and pressure `p` (Pa).
    pub fn at(&self, t: f64, p: f64) -> Fluid {
        self.def.at(t, p)
    }
}

/// A fluid's properties at one state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluid {
    /// Density (kg/m³).
    pub density: f64,
    /// Dynamic viscosity (Pa·s).
    pub viscosity: f64,
    /// Thermal conductivity (W/(m·K)).
    pub conductivity: f64,
    /// Specific heat at constant pressure (J/(kg·K)).
    pub specific_heat: f64,
    /// Volumetric thermal expansion coefficient (1/K): 1/T for an ideal gas; negative for
    /// water below 4 °C.
    pub expansion: f64,
}

impl Fluid {
    /// Kinematic viscosity ν (m²/s).
    pub fn kinematic_viscosity(&self) -> f64 {
        self.viscosity / self.density
    }

    /// Thermal diffusivity α (m²/s).
    pub fn diffusivity(&self) -> f64 {
        self.conductivity / (self.density * self.specific_heat)
    }

    /// Prandtl number.
    pub fn prandtl(&self) -> f64 {
        self.viscosity * self.specific_heat / self.conductivity
    }
}
