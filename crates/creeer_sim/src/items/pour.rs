//! Lumped drain of a liquid pool (G3.2 S5, ADR-0056 addendum): molten
//! matter leaving a source pool over a lip into a receptacle (mould)
//! pool, under gravity, by the Torricelli law. This is the pot→mould
//! matter path at the sim level; nothing calls it in play yet (S2 wires
//! hot sites into the loop, S6 freezes the mould pool).
//!
//! The stream itself is not simulated (research §1.8): the caller states
//! the geometry and the step — discharge coefficient, lip area, gravity,
//! head above the lip, step length, the receptacle's cavity volume and
//! whether the cavity is vented — and this module moves mass and
//! enthalpy for one step:
//!
//! `ṁ = ρ · C_d · A_lip · √(2 · g · h)`  (kg/s; ρ gravity head h in m)
//!
//! capped by the source mass and by the receptacle's free capacity.
//! Every number is caller-supplied data (LAWS 2): no material or flow
//! constant lives here, and no constituent is ever named — the two v1
//! rules below read only each constituent row's `Melting` entry:
//!
//! - **Retained tail (slag).** Constituents with no `Melting` row are
//!   held in the source while its melting content is above the retained
//!   fraction of the pool: the transfer is then drawn pro-rata from the
//!   melting constituents alone. Once the melting content falls to that
//!   tail the whole pool drains pro-rata, slag included — the dregs a
//!   smith pours last. (A pool with no melting constituent at all is
//!   always in its tail, and at pour heat it is wholly solid, so the
//!   phase guard refuses it and nothing drains.) See the ADR for why the
//!   tail is measured on the melting content.
//! - **Gas lock.** `vented` is geometry the caller derived (a cavity
//!   reaching the host surface is open (`solid::cavity_is_open` — the
//!   sprue/vent hole cut by hand). A vented cavity fills to its
//!   full volume; a fully enclosed one fills only to
//!   `sealed_fill_fraction` of it, then refuses (zero transfer) — the
//!   v1 stand-in for a gas-pressure law that does not exist yet.
//!
//! Enthalpy travels with mass: the transferred matter is split off the
//! source bulk (temperature and sensible heat capacity carried) with
//! the composition skewed by the tail rule, then merged into the
//! receptacle by [`LiquidPool::merge`], which lands the merged pool on
//! its alloy curve at the summed joules. Above every constituent's
//! liquidus the alloy specific enthalpy is the mass-weighted sum of the
//! rows' enthalpies, so any composition-skewed split at one temperature
//! conserves the total exactly (to rounding); inside a melting interval
//! the weighted interval itself moves with composition and the sum is
//! the S1 v1 simplification, recorded in the ADR. A step is
//! O(#constituents); invalid parameters (non-finite, negative geometry,
//! fractions outside `[0, 1]`) move nothing.

use super::Bulk;
use super::pool::LiquidPool;
use creeer_materials::MaterialTable;

/// One drain step's caller data (all SI). `rho` is not here: the source
/// pool's own bulk density is the liquid's density — a pool of one named
/// material carries exactly its row's density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrainParams {
    /// Discharge coefficient `C_d` (dimensionless, lip-shape data;
    /// measured band 0.6–0.9 for foundry lips, research §1.8).
    pub discharge: f64,
    /// Lip (sprue) area `A_lip` (m²).
    pub lip_area_m2: f64,
    /// Gravity `g` (m/s²) at the site — planetary data the caller reads,
    /// never a code constant here.
    pub gravity_m_s2: f64,
    /// Head `h` (m): liquid surface height above the lip. Zero or below
    /// spill: zero transfer, both pools bit-unchanged.
    pub head_m: f64,
    /// Step length `dt` (s).
    pub dt_s: f64,
    /// The receptacle cavity's volume (m³).
    pub capacity_m3: f64,
    /// Whether the cavity reaches the host surface (vented/open).
    pub vented: bool,
    /// Gas-lock fill fraction of `capacity_m3` a sealed cavity accepts
    /// before refusing (0..=1; ignored when `vented`).
    pub sealed_fill_fraction: f64,
    /// Retained-tail fraction (0..=1): the pool's melting content, as a
    /// share of the pool, at which never-melting constituents start to
    /// drain with the rest.
    pub retained_fraction: f64,
}

impl DrainParams {
    /// Whether every number is usable data. Anything else refuses the
    /// step whole (zero transfer, pools untouched) rather than moving
    /// matter on a guess.
    fn usable(&self) -> bool {
        self.discharge.is_finite()
            && self.lip_area_m2.is_finite()
            && self.gravity_m_s2.is_finite()
            && self.head_m.is_finite()
            && self.dt_s.is_finite()
            && self.capacity_m3.is_finite()
            && self.discharge >= 0.0
            && self.lip_area_m2 >= 0.0
            && self.gravity_m_s2 >= 0.0
            && self.head_m >= 0.0
            && self.dt_s >= 0.0
            && self.capacity_m3 >= 0.0
            && (0.0..=1.0).contains(&self.sealed_fill_fraction)
            && (0.0..=1.0).contains(&self.retained_fraction)
    }
}

/// Drains `source` into `receptacle` for one step (§module), returning
/// the mass moved (kg). A source that is not partly molten (stored
/// solid fraction 1) moves nothing: solid matter does not pour. The
/// receptacle is a [`LiquidPool`] value the caller holds (S6's home):
/// an empty one (zero mass) simply adopts the transferred matter; a
/// filled one merges by [`LiquidPool::merge`].
pub fn drain(
    source: &mut LiquidPool,
    receptacle: &mut LiquidPool,
    table: &MaterialTable,
    params: &DrainParams,
) -> f64 {
    if !params.usable()
        || params.head_m <= 0.0
        || params.dt_s <= 0.0
        || params.discharge <= 0.0
        || params.lip_area_m2 <= 0.0
    {
        return 0.0;
    }
    // A fully solid pool is not a liquid: it cannot drain over a lip.
    // The stored phase fraction is the S1 pool state (no new
    // bookkeeping); partly molten matter (fraction below 1) drains.
    if !source.partly_molten() {
        return 0.0;
    }
    let src = source.bulk().clone();
    let rho = src.bulk_density;
    if !src.mass.is_finite() || src.mass <= 0.0 || !rho.is_finite() || rho <= 0.0 {
        return 0.0;
    }
    // Torricelli: inherit the head just above the lip.
    let wanted = rho
        * params.discharge
        * params.lip_area_m2
        * (2.0 * params.gravity_m_s2 * params.head_m).sqrt()
        * params.dt_s;
    // Free capacity as a mass at the source density (the capacity is a
    // volume; the metal that fills it arrives at the source's density).
    let Some(receptive_m3) = receptacle_volume(receptacle) else {
        return 0.0;
    };
    let capacity_m3 = if params.vented {
        params.capacity_m3
    } else {
        params.sealed_fill_fraction * params.capacity_m3
    };
    let free_kg = ((capacity_m3 - receptive_m3).max(0.0)) * rho;
    let step = wanted.min(src.mass).min(free_kg);
    if step.is_nan() || step <= 0.0 {
        return 0.0;
    }
    // Retained tail: while melting content is above the tail, only
    // melting constituents move; at or below it, everything moves.
    let elements = source.elements_kg();
    let melts: Vec<bool> = elements
        .iter()
        .map(|(name, _)| table.get(name).is_some_and(|row| row.melting.is_some()))
        .collect();
    let melting_kg: f64 = elements
        .iter()
        .zip(&melts)
        .filter(|(_, m)| **m)
        .map(|((_, kg), _)| kg)
        .sum();
    let eligible_melting_only = melting_kg > params.retained_fraction * src.mass;
    let eligible_kg = if eligible_melting_only {
        melting_kg
    } else {
        elements.iter().map(|(_, kg)| kg).sum()
    };
    if eligible_kg.is_nan() || eligible_kg <= 0.0 {
        return 0.0;
    }
    let moving = step.min(eligible_kg);
    let mut moved: Vec<(String, f64)> = Vec::with_capacity(elements.len());
    let mut remaining: Vec<(String, f64)> = Vec::with_capacity(elements.len());
    for ((name, kg), melts_row) in elements.iter().zip(&melts) {
        let take = if eligible_melting_only && !melts_row {
            0.0
        } else {
            moving * kg / eligible_kg
        };
        if take > 0.0 {
            moved.push((name.clone(), take));
        }
        let left = (kg - take).max(0.0);
        if left > 0.0 {
            remaining.push((name.clone(), left));
        }
    }
    let moved_kg: f64 = moved.iter().map(|(_, kg)| kg).sum();
    if moved_kg.is_nan() || moved_kg <= 0.0 {
        return 0.0;
    }
    // The skewed split: both parts keep the source temperature (one
    // lumped pool, one temperature); densities re-derive from the
    // constituents' own rows, falling back to the source density for a
    // constituent no row resolves.
    let moved_bulk = Bulk {
        mass: moved_kg,
        composition: shares(&moved),
        temperature: src.temperature,
        specific_heat: src.specific_heat,
        grain: src.grain,
        bulk_density: mixed_density(&moved, table, rho),
        phase_fraction_solid: src.phase_fraction_solid,
    };
    let rest_kg: f64 = remaining.iter().map(|(_, kg)| kg).sum();
    let rest = source.bulk_mut();
    rest.mass = rest_kg;
    rest.composition = shares(&remaining);
    if rest_kg > 0.0 {
        rest.bulk_density = mixed_density(&remaining, table, rho);
    }
    // The moved pool re-reads its sensible heat and phase from its own
    // alloy curve where one builds (an unresolvable constituent keeps
    // the source values, as a `LiquidPool` merge would).
    let mut moved_pool = LiquidPool::from_bulk(moved_bulk);
    let _ = moved_pool.set_temperature_k(table, src.temperature);
    // The remainder re-reads its sensible heat and phase from *its* new
    // alloy curve the same way: after a skewed split its composition
    // (hence curve) changed, and the stored source values would be
    // stale for every later reader of the bulk.
    if rest_kg > 0.0 {
        let _ = source.set_temperature_k(table, src.temperature);
    }
    if receptacle.mass() <= 0.0 {
        *receptacle.bulk_mut() = moved_pool.into_bulk();
    } else {
        let _ = receptacle.merge(&moved_pool, table);
    }
    moved_kg
}

/// The receptacle's occupied volume (m³): mass over its bulk density,
/// zero for an empty pool. `None` for a filled pool stating no usable
/// density (its volume cannot be stated, so the step refuses).
fn receptacle_volume(receptacle: &LiquidPool) -> Option<f64> {
    let bulk = receptacle.bulk();
    if bulk.mass <= 0.0 {
        Some(0.0)
    } else if bulk.bulk_density > 0.0 && bulk.bulk_density.is_finite() {
        Some(bulk.mass / bulk.bulk_density)
    } else {
        None
    }
}

/// Mass fractions of `entries` (kg each), in order.
fn shares(entries: &[(String, f64)]) -> Vec<(String, f64)> {
    let total: f64 = entries.iter().map(|(_, kg)| kg).sum();
    if total > 0.0 {
        entries
            .iter()
            .map(|(n, kg)| (n.clone(), kg / total))
            .collect()
    } else {
        Vec::new()
    }
}

/// The volume-mixed density (kg/m³) of `entries`: total mass over total
/// constituent volumes, a constituent with no row (or no usable density)
/// entering at `fallback`.
fn mixed_density(entries: &[(String, f64)], table: &MaterialTable, fallback: f64) -> f64 {
    let (mut kg, mut volume) = (0.0, 0.0);
    for (name, part) in entries {
        let density = table
            .get(name)
            .filter(|row| row.density > 0.0)
            .map_or(fallback, |row| row.density);
        volume += part / density;
        kg += part;
    }
    if kg > 0.0 && volume > 0.0 {
        kg / volume
    } else {
        fallback
    }
}

#[cfg(test)]
#[path = "pour_fix_tests.rs"]
mod pour_fix_tests;
#[cfg(test)]
#[path = "pour_tests.rs"]
mod pour_tests;
