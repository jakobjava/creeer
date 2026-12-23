//! Solidification and the born casting (G3.2 S6, ADR-0056 addendum):
//! a mould pool trades heat with its mould face through one lumped node
//! on its alloy enthalpy curve; at f_s = 1 it is born as an ordinary
//! [`SolidBody`] (cells scaled to the fill/shrinkage book, density =
//! mass / born volume, composition + cooling rate recorded, at solidus).
//! Mould face (v1): perfect contact with a semi-infinite mould,
//! `q'' = e_m (T - T_mould)/sqrt(pi t)`, `e_m = sqrt(k rho c)` of the
//! mould row — freezing time scales with (V/A)^2 (Chvorinov emerges).
//! A larger-modulus liquid riser passing the pack Niyama gate feeds the
//! shrinkage deficit mass-for-mass. `fill_refused`/`merge_pour` have no
//! production caller yet (item 10): the pour action is deferred.

use super::pool::{LiquidPool, temperature_at_enthalpy};
use crate::heat_state::SolidHeat;
use crate::solid::{ConvexCell, ConvexFace, SolidBody};
use creeer_materials::{AlloyTable, Material, MaterialTable, Melting};
use creeer_math::glam::DVec3;
use creeer_thermal::{Enthalpy, Medium, STEFAN_BOLTZMANN, Shape, coefficient};

mod pour;
pub use pour::{fill_refused, merge_pour};

/// Effusivity `e = sqrt(k rho c)` (J/(m^2 K sqrt(s))) at `temperature_k`.
pub fn effusivity_of(material: &Material, temperature_k: f64) -> f64 {
    (material.conductivity.at(temperature_k)
        * material.density
        * material.specific_heat.at(temperature_k))
    .sqrt()
}

/// What a vessel of outer faces `size` (m) gives off when as hot as the melt in it, `melt_k`,
/// to still air at `air_k` and to what stands around (W): lifted off the fire, its walls are
/// no cold mould, and its melt cools only as fast as its outside does.
pub fn hot_vessel_loss_w(
    wall: &Material,
    size: DVec3,
    melt_k: f64,
    air_k: f64,
    pressure_pa: f64,
    gravity: f64,
) -> f64 {
    let area = 2.0 * (size.x * size.y + size.y * size.z + size.x * size.z);
    let across = Shape::Sphere(creeer_math::det::cbrt(size.x * size.y * size.z));
    let film = coefficient(
        &Medium::air(),
        across,
        melt_k,
        air_k,
        pressure_pa,
        0.0,
        gravity,
    );
    let fourth = |t: f64| t * t * t * t;
    let shone = wall.emissivity * STEFAN_BOLTZMANN * (fourth(melt_k) - fourth(air_k));
    area * (film * (melt_k - air_k) + shone)
}

/// The curve a mould pool freezes on: S1 sensible-cp weighting over the
/// alloy family's melting interval where one matches (wide Cu-Sn range),
/// else the pool's weighted curve. `None` if a constituent names no row.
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CastStep {
    pub frozen: bool,
    pub fraction_solid: f64,
    pub temperature_k: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CastBook {
    pub poured_kg: f64,
    pub fed_kg: f64,
    pub casting_mass_kg: f64,
    pub porosity: f64,
    pub sound_density_kg_m3: f64,
    pub cooling_rate_k_s: f64,
    /// Born volume (m^3): cavity shrunk by the alloy shrinkage.
    pub born_volume_m3: f64,
    pub cavity_volume_m3: f64,
}

/// A riser pool and its modulus V/A (m): Chvorinov requires the riser's
/// modulus to exceed the casting's so it freezes last.
#[derive(Debug)]
struct RiserFeed {
    pool: LiquidPool,
    modulus_m: f64,
}

/// One mould pool's thermal node (module docs for the model). The pool
/// bulk is the truth; the node adds contact time and cooling rate.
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
    finished: bool,
}

impl CastingNode {
    /// A node for `pool` against a mould face of `area_m2` at `effusivity`,
    /// mould bulk `mould_k`. `None` for unusable numbers/empty/unmelting pool.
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
            finished: false,
        })
    }

    /// The pool as it stands (the node re-reads its curve each step).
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

    /// The riser pool's mass now (kg).
    pub fn riser_mass_kg(&self) -> f64 {
        self.riser.as_ref().map_or(0.0, |r| r.pool.mass())
    }

    /// Cooling rate recorded so far (K/s).
    pub fn cooling_rate_k_s(&self) -> f64 {
        self.cooling_rate_k_s
    }

    /// Steps the freeze `dt` seconds (10 Hz in play): removes the
    /// mould-face heat from the pool enthalpy on its alloy curve.
    pub fn step(&mut self, dt: f64, table: &MaterialTable, alloys: &AlloyTable) -> CastStep {
        assert!(dt > 0.0 && dt.is_finite(), "a freeze step needs a duration");
        let contact_mid = self.contact_s + 0.5 * dt;
        self.contact_s += dt;
        let over = (self.pool.temperature_k() - self.mould_k).max(0.0);
        let flux = self.effusivity * over / (std::f64::consts::PI * contact_mid).sqrt();
        self.give_up(flux * self.area_m2, self.mould_k, dt, table, alloys)
    }

    /// Takes `watts` out of the pool for `dt` seconds, never cooling it below `floor_k`.
    pub fn give_up(
        &mut self,
        watts: f64,
        floor_k: f64,
        dt: f64,
        table: &MaterialTable,
        alloys: &AlloyTable,
    ) -> CastStep {
        self.elapsed_s += dt;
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
        // The pool cannot be pulled below the mould bulk temperature by
        // this face in one step: clamp the enthalpy at that floor — but
        // never above the step's starting enthalpy (a mould hotter than
        // the pool books no heat through the floor, round-1 item 8).
        let h0 = mass * curve.at(t0);
        let h_floor = (mass * curve.at(floor_k)).min(h0);
        let h1 = (h0 - watts * dt).max(h_floor);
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
                _ => (watts / mass) / curve.sensible_specific_heat(t1),
            };
        }
        CastStep {
            frozen: self.pool.fraction_solid() >= 1.0,
            fraction_solid: self.pool.fraction_solid(),
            temperature_k: t1,
        }
    }

    /// Finishes a frozen pool into its born casting over `cavity_cells`.
    /// One-shot (item 7): a second call returns `None` and books nothing.
    /// Density book (items 4-5): fill volume = poured/liquid_density
    /// (clamped to the cavity), dimensional volume = fill shrunk by the
    /// alloy shrinkage, born volume = larger of that and mass at sound
    /// density — born density never exceeds sound, a half-full mould
    /// births half volume, deficit books as porosity (or riser feed).
    /// `None` while unfrozen, out of domain (item 6), or cavity unusable.
    pub fn finish(
        &mut self,
        cavity_cells: &[ConvexCell],
        cavity_volume_m3: f64,
        _table: &MaterialTable,
        alloys: &AlloyTable,
    ) -> Option<(SolidBody, CastBook)> {
        if self.finished
            || cavity_cells.is_empty()
            || !(cavity_volume_m3 > 0.0 && cavity_volume_m3.is_finite())
            || self.pool.fraction_solid() < 1.0
        {
            return None;
        }
        let composition = self.pool.bulk().composition.clone();
        if alloys.family_domain_refused(&composition) {
            return None;
        }
        let sound = alloys
            .sound_density(&composition)
            .unwrap_or_else(|| self.pool.bulk().bulk_density);
        if sound <= 0.0 || !sound.is_finite() {
            return None;
        }
        let poured = self.pool.mass();
        let liquid = alloys
            .liquid_density(&composition)
            .filter(|l| *l > 0.0)
            .unwrap_or(sound);
        let keep = 1.0 - alloys.shrinkage_linear(&composition).unwrap_or(0.0);
        let fill_vol = (poured / liquid).min(cavity_volume_m3);
        let v_dims = fill_vol * keep * keep * keep;
        let deficit = (sound * v_dims - poured).max(0.0);
        // Peek the riser feed (split only once the birth is certain).
        let mut fed = 0.0;
        if let Some(riser) = &self.riser {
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
            }
        }
        let v_target = v_dims.max((poured + fed) / sound);
        let born_cells = scale_cells(
            cavity_cells,
            creeer_math::det::cbrt(v_target / cavity_volume_m3),
        )?;
        let born_volume: f64 = born_cells.iter().map(|c| c.volume).sum();
        if born_volume <= 0.0 || !born_volume.is_finite() {
            return None;
        }
        if fed > 0.0
            && let Some(riser) = &mut self.riser
        {
            // The fed mass leaves the riser pool whole (its bulk split
            // keeps its shares); the casting books it.
            let _taken = riser.pool.bulk_mut().split(fed);
        }
        self.finished = true;
        let casting_mass = poured + fed;
        let density = casting_mass / born_volume;
        let porosity = (1.0 - density / sound).clamp(0.0, 1.0);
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

/// Cells scaled about their centroid by `k` (normals stand, offsets
/// scale). `None` if every scaled cell degenerates.
fn scale_cells(cells: &[ConvexCell], k: f64) -> Option<Vec<ConvexCell>> {
    let total: f64 = cells.iter().map(|c| c.volume).sum();
    if total <= 0.0 || total.is_nan() {
        return None;
    }
    let centre = cells
        .iter()
        .map(|c| c.centroid * c.volume)
        .sum::<creeer_math::glam::DVec3>()
        / total;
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
#[cfg(test)]
#[path = "casting_tests4.rs"]
mod casting_tests4;
