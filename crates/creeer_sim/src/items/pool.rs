//! The liquid pool (G3.2 S1, ADR-0056 addendum): a [`Bulk`] recognised as
//! partly or wholly molten matter. There is no pool item kind and no pool
//! type in the world: a pool *is* a bulk whose `phase_fraction_solid` is
//! below 1, carrying its composition (kg per named constituent) and its
//! temperature. This facade reads the enthalpy side of that bulk: the alloy
//! enthalpy curve built from its composition's material rows, the solid
//! fraction that curve implies, and enthalpy-exact temperature changes.
//!
//! The alloy curve (v1): each constituent's specific-heat curve mass-weights
//! into one curve, the solidus/liquidus temperatures mass-weight over the
//! constituents that melt, and the latent heat mass-weights over all of
//! them (never renormalised — that would invent fusion energy). A pool of
//! one named material therefore carries exactly that row's melting (copper
//! sharp at its melting point, the reference bronze wide over its
//! interval); a pool mixed from pure rows gets the weighted interval — a
//! sharp-ish melt at the weighted temperature, where the real alloy
//! freezes over a wide mush. That mixed-row interval is a deliberate v1
//! simplification, accepted for deferral to S6 (the lead's decision, fix
//! round 1): the wide alloy interval from composition (a bronze Sn%
//! curve) is the casting step's curve data, and until it lands melting a
//! bronze pool means starting it from the bronze row itself. No
//! constituent is named here: any composition whose names are material
//! rows (shipped or invented) forms a pool.

use super::Bulk;
use creeer_materials::{Curve, Material, MaterialTable, Melting};
use creeer_thermal::Enthalpy;

/// A bulk as a (partly) molten pool: its matter, its heat and its phase.
#[derive(Clone, Debug, PartialEq)]
pub struct LiquidPool {
    bulk: Bulk,
}

impl LiquidPool {
    /// A pool over an existing bulk (wherever the bulk already lives: inside
    /// a container piece, a pocket, a charge). The bulk's stored phase is
    /// taken as it stands; [`Self::sync_phase`] re-reads it from its curve.
    pub fn from_bulk(bulk: Bulk) -> Self {
        Self { bulk }
    }

    /// `mass` kg of one material at `temperature_k`, as a pool: the bulk
    /// from [`Bulk::of`], whose phase already follows the material's curve.
    pub fn new(material: &Material, mass: f64, temperature_k: f64) -> Self {
        Self::from_bulk(Bulk::of(material, mass, temperature_k))
    }

    /// A pool from named masses (kg per composition name, the names being
    /// material rows): the composition is their shares, the density mixes
    /// by volume, and the phase follows the alloy curve at the temperature.
    /// `None` if a name is no material row.
    pub fn from_element_masses(
        elements: &[(String, f64)],
        temperature_k: f64,
        table: &MaterialTable,
    ) -> Option<Self> {
        // Negative (or non-finite) constituent matter is no pool at all,
        // whatever the total: the composition shares must stay fractions.
        if elements.iter().any(|(_, kg)| !kg.is_finite() || *kg < 0.0) {
            return None;
        }
        let mass: f64 = elements.iter().map(|(_, kg)| kg).sum();
        if mass <= 0.0 {
            return None;
        }
        let mut composition = Vec::with_capacity(elements.len());
        let mut specific_heat = 0.0;
        let mut inv_density = 0.0;
        for (name, kg) in elements {
            let row = table.get(name)?;
            composition.push((name.clone(), kg / mass));
            specific_heat += kg * row.specific_heat.at(temperature_k);
            inv_density += kg / row.density;
        }
        let mut pool = Self {
            bulk: Bulk {
                mass,
                composition,
                temperature: temperature_k,
                specific_heat: specific_heat / mass,
                grain: 0.0,
                bulk_density: mass / inv_density,
                phase_fraction_solid: 1.0,
            },
        };
        pool.sync_phase(table)?;
        Some(pool)
    }

    /// The pool back as the bulk it wraps.
    pub fn into_bulk(self) -> Bulk {
        self.bulk
    }

    /// The wrapped bulk.
    pub fn bulk(&self) -> &Bulk {
        &self.bulk
    }

    /// The wrapped bulk, mutably (its owner keeps it wherever it lives).
    pub fn bulk_mut(&mut self) -> &mut Bulk {
        &mut self.bulk
    }

    /// Its mass (kg).
    pub fn mass(&self) -> f64 {
        self.bulk.mass
    }

    /// Its temperature (K).
    pub fn temperature_k(&self) -> f64 {
        self.bulk.temperature
    }

    /// Its stored solid fraction: 1 all solid, 0 all liquid, between partly
    /// molten.
    pub fn fraction_solid(&self) -> f64 {
        self.bulk.phase_fraction_solid
    }

    /// Whether any of it is liquid.
    pub fn partly_molten(&self) -> bool {
        self.bulk.phase_fraction_solid < 1.0
    }

    /// Kilograms per named constituent, from the composition.
    pub fn elements_kg(&self) -> Vec<(String, f64)> {
        self.bulk
            .composition
            .iter()
            .map(|(name, share)| (name.clone(), share * self.bulk.mass))
            .collect()
    }

    /// The alloy enthalpy curve of its composition (see the module docs):
    /// `None` if a constituent is no material row in `table`.
    pub fn alloy_enthalpy(&self, table: &MaterialTable) -> Option<Enthalpy> {
        let mut rows: Vec<(f64, &Material)> = Vec::with_capacity(self.bulk.composition.len());
        for (name, share) in &self.bulk.composition {
            rows.push((*share, table.get(name)?));
        }
        Some(alloy_enthalpy_of(&rows))
    }

    /// Its enthalpy (J) on its alloy curve at its temperature.
    pub fn enthalpy_j(&self, table: &MaterialTable) -> Option<f64> {
        let alloy = self.alloy_enthalpy(table)?;
        Some(self.bulk.mass * alloy.at(self.bulk.temperature))
    }

    /// The solid fraction its alloy curve implies at its temperature: the
    /// stored phase, re-read from the curve.
    pub fn enthalpy_fraction_solid(&self, table: &MaterialTable) -> Option<f64> {
        let alloy = self.alloy_enthalpy(table)?;
        Some(alloy.fraction_solid(alloy.at(self.bulk.temperature)))
    }

    /// Re-reads the stored phase from the alloy curve at the bulk's current
    /// temperature, returning it. `None` if the curve cannot be built.
    pub fn sync_phase(&mut self, table: &MaterialTable) -> Option<f64> {
        let phase = self.enthalpy_fraction_solid(table)?;
        self.bulk.phase_fraction_solid = phase;
        Some(phase)
    }

    /// Sets its temperature, re-reading its phase and heat capacity from the
    /// alloy curve. `None` if the curve cannot be built (nothing changes).
    pub fn set_temperature_k(&mut self, table: &MaterialTable, temperature_k: f64) -> Option<()> {
        let alloy = self.alloy_enthalpy(table)?;
        Self::set_on(&mut self.bulk, &alloy, temperature_k);
        Some(())
    }

    /// Adds `joules` to its enthalpy (either sign), landing on the alloy
    /// curve's temperature for the new total. `None` if the curve cannot be
    /// built (nothing changes).
    pub fn add_enthalpy_j(&mut self, table: &MaterialTable, joules: f64) -> Option<()> {
        let alloy = self.alloy_enthalpy(table)?;
        let total = self.bulk.mass * alloy.at(self.bulk.temperature) + joules;
        let temperature =
            temperature_at_enthalpy(&alloy, total / self.bulk.mass, self.bulk.temperature);
        Self::set_on(&mut self.bulk, &alloy, temperature);
        Some(())
    }

    /// Pours `other` into this pool: elements, mass and phase merge as bulks
    /// merge, and the temperature then lands on the *merged* alloy curve at
    /// the summed enthalpy, so the joules before and after agree to the
    /// curve solver's tolerance. Returns `None` when either pool's curve
    /// cannot be built; the bulks have still merged (heat-capacity weighted,
    /// as any bulks merge) in that case.
    pub fn merge(&mut self, other: &LiquidPool, table: &MaterialTable) -> Option<()> {
        // Capture both enthalpies first (each on its own curve), then merge
        // unconditionally: a pool with no buildable curve still pours and
        // mixes; only the enthalpy-exact landing is skipped.
        let before = (self.enthalpy_j(table), other.enthalpy_j(table));
        self.bulk.merge(&other.bulk);
        let (Some(first), Some(second)) = before else {
            return None;
        };
        let alloy = self.alloy_enthalpy(table)?;
        let temperature = temperature_at_enthalpy(
            &alloy,
            (first + second) / self.bulk.mass,
            self.bulk.temperature,
        );
        Self::set_on(&mut self.bulk, &alloy, temperature);
        Some(())
    }

    /// The sensible specific-heat curve of its composition (the `cp`
    /// half of [`Self::alloy_enthalpy`], for callers building an enthalpy
    /// with their own melting interval — the casting step's alloy curves).
    pub fn sensible_curve(&self, table: &MaterialTable) -> Option<Curve> {
        let mut rows: Vec<(f64, &Material)> = Vec::with_capacity(self.bulk.composition.len());
        for (name, share) in &self.bulk.composition {
            rows.push((*share, table.get(name)?));
        }
        Some(alloy_curves_of(&rows).0)
    }

    /// Books a temperature on a bulk from an alloy curve: the temperature
    /// itself, the curve's *sensible* specific heat there as the bulk's
    /// specific heat (the one meaning that field has everywhere — latent
    /// heat lives in the curve and the phase fraction, never in it), and
    /// the solid fraction the curve implies there.
    pub(super) fn set_on(bulk: &mut Bulk, alloy: &Enthalpy, temperature_k: f64) {
        bulk.temperature = temperature_k;
        bulk.specific_heat = alloy.sensible_specific_heat(temperature_k);
        bulk.phase_fraction_solid = alloy.fraction_solid(alloy.at(temperature_k));
    }
}

/// The temperature (K) at a specific enthalpy (J/kg) on an alloy curve,
/// by bracketed bisection from `guess`. H rises everywhere (positive heat
/// capacity), so the root is unique and bracketable; bisection rather than
/// `Enthalpy::temperature`'s Newton because one large enthalpy step across
/// the melting interval overshoots the latent cliff: from above the
/// interval Newton jumps below it by the latent heat over the sensible
/// capacity (hundreds of kelvin), then crawls back one sensible step per
/// iteration and exhausts its iterations still hot. Bisection halves the
/// bracket either way, to rounding in 200 steps.
pub(super) fn temperature_at_enthalpy(alloy: &Enthalpy, specific_enthalpy: f64, guess: f64) -> f64 {
    let (mut lo, mut hi) = (guess, guess);
    let mut span = 1.0;
    for _ in 0..100 {
        if alloy.at(lo) <= specific_enthalpy {
            break;
        }
        hi = lo;
        lo -= span;
        span *= 2.0;
    }
    span = 1.0;
    for _ in 0..100 {
        if alloy.at(hi) >= specific_enthalpy {
            break;
        }
        lo = hi;
        hi += span;
        span *= 2.0;
    }
    // No early exit on the bracket width: inside a melting interval dH/dT is
    // the latent heat over a kelvin, so a 1e-9-relative temperature bracket
    // is a loose enthalpy bracket there. Halve to rounding instead.
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if alloy.at(mid) < specific_enthalpy {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// The alloy curve of mass-weighted rows: the specific heats
/// mass-weight point by point over the union of their breakpoints; the
/// solidus/liquidus temperatures mass-weight over the rows that melt,
/// renormalised to their share; the latent heat mass-weights over *all*
/// rows (a never-melting row contributes 0) — renormalising it would
/// invent fusion energy per kg of alloy (LAWS 3).
fn alloy_enthalpy_of(rows: &[(f64, &Material)]) -> Enthalpy {
    let (specific_heat, melting) = alloy_curves_of(rows);
    Enthalpy::new(&specific_heat, melting)
}

/// The two halves of [`alloy_enthalpy_of`]: the mass-weighted sensible
/// specific-heat curve and the weighted melting interval.
fn alloy_curves_of(rows: &[(f64, &Material)]) -> (Curve, Option<Melting>) {
    let mut breaks: Vec<f64> = rows
        .iter()
        .flat_map(|(_, row)| row.specific_heat.points().iter().map(|(t, _)| *t))
        .collect();
    breaks.sort_by(f64::total_cmp);
    breaks.dedup();
    let points: Vec<(f64, f64)> = breaks
        .iter()
        .map(|&t| {
            (
                t,
                rows.iter()
                    .map(|(share, row)| share * row.specific_heat.at(t))
                    .sum(),
            )
        })
        .collect();
    let specific_heat = if points.is_empty() {
        Curve::constant(0.0)
    } else {
        Curve::new(points).expect("breaks increase by construction")
    };
    let melting: Option<Melting> = {
        let shares: f64 = rows
            .iter()
            .filter_map(|(share, row)| row.melting.map(|_| share))
            .sum();
        (shares > 0.0).then(|| {
            let mean = |pick: fn(Melting) -> f64| {
                rows.iter()
                    .filter_map(|(share, row)| row.melting.map(|m| share * pick(m)))
                    .sum::<f64>()
                    / shares
            };
            Melting {
                solidus: mean(|m| m.solidus),
                liquidus: mean(|m| m.liquidus),
                latent_heat: rows
                    .iter()
                    .map(|(share, row)| share * row.melting.map_or(0.0, |m| m.latent_heat))
                    .sum(),
            }
        })
    };
    (specific_heat, melting)
}

#[cfg(test)]
#[path = "pool_tests.rs"]
mod pool_tests;
