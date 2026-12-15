//! Solidification and the born casting (G3.2 S6, ADR-0056 addendum;
//! research sections 1.9/1.10): a mould pool — a [`LiquidPool`] held in a
//! mould cavity — trades heat with its mould face through one lumped
//! thermal node, its liquid fraction following the alloy enthalpy curve
//! through the freezing interval. At solid fraction 1 the pool is born as
//! an ordinary [`SolidBody`]: the cavity cells shrunk by the alloy's
//! linear shrinkage (pack data), density = poured mass over born volume
//! (porosity implicit), composition and the cooling rate recorded at
//! freezing on the solid, temperature at the solidus so it then cools as
//! any hot solid does.
//!
//! The mould face model (stated v1): perfect contact with a semi-infinite
//! mould at its initial temperature; flux `q'' = e_m (T_pool - T_mould) /
//! sqrt(pi * t_contact)`, `e_m = sqrt(k rho c)` of the mould row (sand
//! ~800-1200, stone ~1500-2000, iron ~14000 J/(m^2 K sqrt(s)), research
//! 1.7). Cumulative heat grows with sqrt(t), so freezing time scales with
//! (V/A)^2 — Chvorinov's rule (1.9.1) emerges from the contact physics.
//! Open-top radiation/convection and contact resistance are deferred.
//!
//! Riser feed (stated v1): a riser pool of larger modulus (V/A) than the
//! casting, still liquid at freeze end and passing the pack's
//! Niyama-style gradient gate (flagged estimate in the alloy data), feeds
//! the shrinkage deficit mass-for-mass out of its own pool. The casting
//! modulus is the cavity's V over this node's contact area.

use super::pool::{LiquidPool, temperature_at_enthalpy};
use crate::heat_state::SolidHeat;
use crate::solid::{ConvexCell, ConvexFace, SolidBody};
use creeer_materials::{AlloyTable, Material, MaterialTable, Melting};
use creeer_thermal::Enthalpy;

/// A mould material's thermal effusivity `e = sqrt(k rho c)`
/// (J/(m^2 K sqrt(s))) at `temperature_k`, from its pack row.
pub fn effusivity_of(material: &Material, temperature_k: f64) -> f64 {
    (material.conductivity.at(temperature_k)
        * material.density
        * material.specific_heat.at(temperature_k))
    .sqrt()
}

/// The enthalpy curve a mould pool freezes on: its constituents' sensible
/// heat (the S1 pool weighting, one path) over the alloy family's melting
/// interval where a family matches the composition (the wide Cu-Sn range,
/// S6's refinement of the S1 mixed-row interval), else the pool's own
/// weighted curve. `None` if a constituent names no material row.
pub fn alloy_curve(
    pool: &LiquidPool,
    table: &MaterialTable,
    alloys: &AlloyTable,
) -> Option<Enthalpy> {
    let composition = &pool.bulk().composition;
    match alloys.melting(composition) {
        Some(melting) => Some(Enthalpy::new(&pool.sensible_curve(table)?, Some(melting))),
        None => pool.alloy_enthalpy(table),
    }
}

/// Pours `other` into `dst` landing on the alloy curve: both enthalpies
/// read on their alloy curves, bulks merged, temperature landed on the
/// merged alloy curve at the summed joules (`LiquidPool::merge`'s book on
/// the S6 curves — pouring into a freezing mould pool must not re-melt it
/// onto the S1 weighted sharp interval). Returns false without merging
/// when either alloy curve cannot be built.
pub fn merge_pour(
    dst: &mut LiquidPool,
    other: &LiquidPool,
    table: &MaterialTable,
    alloys: &AlloyTable,
) -> bool {
    let (Some(cd), Some(cs)) = (
        alloy_curve(dst, table, alloys),
        alloy_curve(other, table, alloys),
    ) else {
        return false;
    };
    let total_j =
        dst.mass() * cd.at(dst.temperature_k()) + other.mass() * cs.at(other.temperature_k());
    dst.bulk_mut().merge(other.bulk());
    let Some(cm) = alloy_curve(dst, table, alloys) else {
        return false;
    };
    let temperature = temperature_at_enthalpy(&cm, total_j / dst.mass(), dst.bulk().temperature);
    LiquidPool::set_on(dst.bulk_mut(), &cm, temperature);
    true
}

/// Whether a filling front can no longer advance (misrun, T4): the pool's
/// temperature is below its alloy liquidus with solid fraction above the
/// family's misrun share (pack data, flagged estimate). No family, no
/// curve: no refusal is invented — the caller keeps filling.
pub fn fill_refused(pool: &LiquidPool, table: &MaterialTable, alloys: &AlloyTable) -> bool {
    let Some(curve) = alloy_curve(pool, table, alloys) else {
        return false;
    };
    let Some((_, liquidus)) = curve.melting() else {
        return false;
    };
    let Some(share) = alloys.misrun_fraction(&pool.bulk().composition) else {
        return false;
    };
    pool.temperature_k() < liquidus && curve.fraction_solid(curve.at(pool.temperature_k())) > share
}

/// One freeze step's outcome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CastStep {
    /// The pool reached solid fraction 1 this step (or already was).
    pub frozen: bool,
    /// Solid fraction now (0 liquid, 1 solid).
    pub fraction_solid: f64,
    /// Pool temperature now (K).
    pub temperature_k: f64,
}

/// The books of one finished casting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CastBook {
    /// Pool mass poured into the casting (kg).
    pub poured_kg: f64,
    /// Mass fed from the riser into the casting (kg, 0 unfed).
    pub fed_kg: f64,
    /// Born casting mass (kg): poured + fed, nothing created.
    pub casting_mass_kg: f64,
    /// Porosity share: 1 - born density / sound density (0 sound).
    pub porosity: f64,
    /// Sound density of the composition (kg/m^3, alloy data).
    pub sound_density_kg_m3: f64,
    /// Cooling rate recorded through the freezing range (K/s).
    pub cooling_rate_k_s: f64,
    /// Born volume (m^3): cavity shrunk by the alloy shrinkage.
    pub born_volume_m3: f64,
    /// Cavity volume as stated (m^3, unshrunk).
    pub cavity_volume_m3: f64,
}

/// A riser pool attached to a casting node: its own pool (still liquid at
/// freeze end feeds) and its modulus V/A (m) — Chvorinov's rule requires
/// the riser's modulus to exceed the casting's so it freezes last.
#[derive(Debug)]
struct RiserFeed {
    pool: LiquidPool,
    modulus_m: f64,
}

/// One mould pool's thermal node (see the module docs for the model).
/// The pool is the truth (its bulk lives wherever the caller keeps it —
/// the server writes it back into the mould piece each step); the node
/// adds only contact time and the recorded cooling rate.
#[derive(Debug)]
pub struct CastingNode {
    pool: LiquidPool,
    area_m2: f64,
    effusivity: f64,
    mould_k: f64,
    contact_s: f64,
    elapsed_s: f64,
    liquidus_crossed_s: Option<f64>,
    cooling_rate_k_s: f64,
    riser: Option<RiserFeed>,
}

impl CastingNode {
    /// A node for `pool` against a mould face of `area_m2` contact area
    /// and `effusivity` (J/(m^2 K sqrt(s))), the mould bulk at `mould_k`.
    /// `None` for unusable numbers, an empty pool, or a pool whose alloy
    /// curve does not melt (nothing to freeze).
    pub fn new(
        pool: LiquidPool,
        area_m2: f64,
        effusivity: f64,
        mould_k: f64,
        table: &MaterialTable,
        alloys: &AlloyTable,
    ) -> Option<Self> {
        if !(area_m2 > 0.0 && effusivity > 0.0 && mould_k > 0.0)
            || pool.mass() <= 0.0
            || alloy_curve(&pool, table, alloys)?.melting().is_none()
        {
            return None;
        }
        Some(Self {
            pool,
            area_m2,
            effusivity,
            mould_k,
            contact_s: 0.0,
            elapsed_s: 0.0,
            liquidus_crossed_s: None,
            cooling_rate_k_s: 0.0,
            riser: None,
        })
    }

    /// The pool as it stands (pours into it go through here — the node
    /// re-reads its alloy curve each step, so added metal just joins).
    pub fn pool(&self) -> &LiquidPool {
        &self.pool
    }

    /// The pool, mutably (a drain's receptacle while filling).
    pub fn pool_mut(&mut self) -> &mut LiquidPool {
        &mut self.pool
    }

    /// Attaches a riser pool of the given modulus (m) to feed shrinkage.
    pub fn set_riser(&mut self, pool: LiquidPool, modulus_m: f64) {
        self.riser = Some(RiserFeed { pool, modulus_m });
    }

    /// The riser pool's mass now (kg; 0 with no riser attached).
    pub fn riser_mass_kg(&self) -> f64 {
        self.riser.as_ref().map_or(0.0, |r| r.pool.mass())
    }

    /// The cooling rate recorded so far (K/s, through the freezing range).
    pub fn cooling_rate_k_s(&self) -> f64 {
        self.cooling_rate_k_s
    }

    /// Steps the freeze `dt` seconds (the 10 Hz island rate in play;
    /// any positive step in tests). Removes the mould-face heat booked
    /// above from the pool enthalpy and lands it on its alloy curve.
    pub fn step(&mut self, dt: f64, table: &MaterialTable, alloys: &AlloyTable) -> CastStep {
        assert!(dt > 0.0 && dt.is_finite(), "a freeze step needs a duration");
        let Some(curve) = alloy_curve(&self.pool, table, alloys) else {
            return CastStep {
                frozen: self.pool.fraction_solid() >= 1.0,
                fraction_solid: self.pool.fraction_solid(),
                temperature_k: self.pool.temperature_k(),
            };
        };
        let (solidus, liquidus) = curve.melting().unwrap_or((0.0, 0.0));
        let mass = self.pool.mass();
        let t0 = self.pool.temperature_k();
        let contact_mid = self.contact_s + 0.5 * dt;
        self.contact_s += dt;
        self.elapsed_s += dt;
        let flux = if t0 > self.mould_k && contact_mid > 0.0 {
            self.effusivity * (t0 - self.mould_k) / (std::f64::consts::PI * contact_mid).sqrt()
        } else {
            0.0
        };
        // The pool cannot be pulled below the mould bulk temperature by
        // this face in one step: clamp the enthalpy at that floor.
        let h_floor = mass * curve.at(self.mould_k);
        let h1 = (mass * curve.at(t0) - flux * self.area_m2 * dt).max(h_floor);
        let t1 = temperature_at_enthalpy(&curve, h1 / mass, t0);
        LiquidPool::set_on(self.pool.bulk_mut(), &curve, t1);
        if self.liquidus_crossed_s.is_none() && t0 > liquidus && t1 <= liquidus {
            self.liquidus_crossed_s = Some(self.elapsed_s);
        }
        if t0 > solidus && t1 <= solidus {
            self.cooling_rate_k_s = match self.liquidus_crossed_s {
                Some(tc) if liquidus > solidus && self.elapsed_s > tc => {
                    (liquidus - solidus) / (self.elapsed_s - tc)
                }
                // A sharp melt (or a pool primed inside its interval):
                // the sensible cooling rate the face is imposing now.
                _ => (flux * self.area_m2 / mass) / curve.sensible_specific_heat(t1),
            };
        }
        CastStep {
            frozen: self.pool.fraction_solid() >= 1.0,
            fraction_solid: self.pool.fraction_solid(),
            temperature_k: t1,
        }
    }

    /// Finishes a frozen pool into its born casting over `cavity_cells`
    /// (the mould cavity in the casting's own frame, volume
    /// `cavity_volume_m3`): cells shrunk by the alloy shrinkage, density
    /// = (poured + any riser feed) / born volume. `None` while the pool
    /// is not frozen, or the cavity is empty/unusable — nothing is fed
    /// or booked in that case.
    pub fn finish(
        &mut self,
        cavity_cells: &[ConvexCell],
        cavity_volume_m3: f64,
        _table: &MaterialTable,
        alloys: &AlloyTable,
    ) -> Option<(SolidBody, CastBook)> {
        if cavity_cells.is_empty()
            || !(cavity_volume_m3 > 0.0 && cavity_volume_m3.is_finite())
            || self.pool.fraction_solid() < 1.0
        {
            return None;
        }
        let composition = self.pool.bulk().composition.clone();
        let shrinkage = alloys.shrinkage_linear(&composition).unwrap_or(0.0);
        let born_cells = shrink_cells(cavity_cells, shrinkage)?;
        let born_volume: f64 = born_cells.iter().map(|c| c.volume).sum();
        if born_volume <= 0.0 || !born_volume.is_finite() {
            return None;
        }
        let sound = alloys
            .sound_density(&composition)
            .unwrap_or_else(|| self.pool.bulk().bulk_density);
        let poured = self.pool.mass();
        let deficit = (sound * born_volume - poured).max(0.0);
        let mut fed = 0.0;
        if let Some(riser) = &mut self.riser {
            let casting_modulus = cavity_volume_m3 / self.area_m2;
            let liquid_share = 1.0 - riser.pool.fraction_solid();
            let solidus = alloys
                .melting(&composition)
                .map_or(self.mould_k, |m: Melting| m.solidus);
            let gradient = (solidus - self.mould_k) / casting_modulus.max(1e-9);
            if riser.modulus_m > casting_modulus
                && liquid_share > 0.0
                && alloys.feeding_open(self.cooling_rate_k_s, gradient)
            {
                fed = deficit.min(riser.pool.mass() * liquid_share);
                if fed > 0.0 {
                    // The fed mass leaves the riser pool whole (its bulk
                    // split keeps its shares); the casting books it.
                    let _taken = riser.pool.bulk_mut().split(fed);
                }
            }
        }
        let casting_mass = poured + fed;
        let density = casting_mass / born_volume;
        let porosity = if sound > 0.0 {
            (1.0 - density / sound).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let material = match alloys.family_for(&composition) {
            Some((family, pct)) => format!("{family}-{pct:.0}"),
            None => composition
                .iter()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or_else(|| "casting".to_owned(), |(name, _)| name.clone()),
        };
        let mut solid = SolidBody::from_cells(born_cells, material, density, None);
        solid.alloy = composition;
        solid.cooling_rate_k_s = self.cooling_rate_k_s;
        solid.heat = SolidHeat::uniform(self.pool.temperature_k());
        Some((
            solid,
            CastBook {
                poured_kg: poured,
                fed_kg: fed,
                casting_mass_kg: casting_mass,
                porosity,
                sound_density_kg_m3: sound,
                cooling_rate_k_s: self.cooling_rate_k_s,
                born_volume_m3: born_volume,
                cavity_volume_m3,
            },
        ))
    }
}

/// The cavity cells shrunk about their volume centroid by a linear
/// fraction (uniform scaling: face normals stand, offsets scale about the
/// centroid). `None` if every shrunk cell degenerates.
fn shrink_cells(cells: &[ConvexCell], linear_fraction: f64) -> Option<Vec<ConvexCell>> {
    let total: f64 = cells.iter().map(|c| c.volume).sum();
    if total <= 0.0 || total.is_nan() {
        return None;
    }
    let centre = cells
        .iter()
        .map(|c| c.centroid * c.volume)
        .sum::<creeer_math::glam::DVec3>()
        / total;
    let k = 1.0 - linear_fraction;
    let mut out = Vec::with_capacity(cells.len());
    for cell in cells {
        let vertices: Vec<_> = cell
            .vertices
            .iter()
            .map(|v| centre + (*v - centre) * k)
            .collect();
        let faces: Vec<ConvexFace> = cell
            .faces
            .iter()
            .map(|f| ConvexFace {
                normal: f.normal,
                offset: f.normal.dot(centre) + (f.offset - f.normal.dot(centre)) * k,
                ring: f.ring.clone(),
                surface: f.surface,
            })
            .collect();
        if let Some(shrunk) = ConvexCell::from_mesh(vertices, faces) {
            out.push(shrunk);
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
#[path = "casting_tests.rs"]
mod casting_tests;
#[cfg(test)]
#[path = "casting_tests2.rs"]
mod casting_tests2;
#[cfg(test)]
#[path = "casting_tests3.rs"]
mod casting_tests3;
