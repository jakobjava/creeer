//! What missed (ADR-0168): something molten that lands on no opening runs out there as a puddle,
//! gives its heat to what it lies on, and is set metal once no more comes.

use super::pour::Landing;
use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::{AMBIENT_K, book_surface_joules};
use creeer_sim::items::Item;
use creeer_sim::items::casting::{CastingNode, alloy_curve};
use creeer_sim::items::kit::Densities;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::solid::{FaceSurface, shapes};

/// How deep a molten metal lies on what it does not wet (m): twice its capillary length,
/// √(σ/ρg), 2.8 mm for tin and 3.8 mm for bronze (Iida & Guthrie's surface tensions).
const DEEP: f64 = 0.006;
/// Landing this near a puddle's rim (m) it joins it.
const JOINS: f64 = 0.03;
/// Less than this (kg) is a splash: loose drops, no puddle.
const SPLASH: f64 = 0.002;
/// It is set this long (ticks) after the last of it came.
const SETS: u64 = 30;
/// The puddle's outline has so many sides.
const SIDES: u8 = 16;

/// A puddle still running.
#[derive(Debug)]
pub(super) struct Spill {
    out_of: EntityId,
    pool: LiquidPool,
    landing: Landing,
    last: u64,
}

#[cfg(test)]
impl Spill {
    pub(super) fn mass(&self) -> f64 {
        self.pool.mass()
    }
}

/// A round puddle of `volume` (m³): how wide it is about its middle, and how deep (m).
fn puddle(volume: f64) -> (f64, f64) {
    let wide = (volume / (std::f64::consts::PI * DEEP)).sqrt();
    if wide >= DEEP {
        return (wide, DEEP);
    }
    // (A drop: as wide as it is deep.)
    let r = creeer_math::det::cbrt(volume / std::f64::consts::PI);
    (r, r)
}

impl ServerWorld {
    /// More runs out of `out_of` and lands beside every vessel; how wide the puddle is now (m).
    pub(super) fn spills(&mut self, out_of: EntityId, more: LiquidPool, landing: &Landing) -> f64 {
        let Some(densities) = self.items.densities.clone() else {
            return 0.0;
        };
        let wide = |p: &LiquidPool| puddle(p.mass() / p.bulk().bulk_density).0;
        let tick = self.tick;
        let joins = self.spilling.iter_mut().find(|s| {
            s.out_of == out_of
                && (s.landing.at - landing.at).length() < wide(&s.pool) + JOINS
                && s.pool.elements_kg().len() == more.elements_kg().len()
        });
        if let Some(s) = joins {
            let before = s.pool.clone();
            if s.pool.merge(&more, densities.materials()).is_some() {
                s.last = tick;
                return wide(&s.pool);
            }
            s.pool = before;
        }
        let now = wide(&more);
        self.spilling.push(Spill {
            out_of,
            pool: more,
            landing: *landing,
            last: tick,
        });
        now
    }

    /// The puddles nothing more runs into set; `all` of them, if the world is to be saved.
    pub fn spills_settle(&mut self, all: bool) {
        let tick = self.tick;
        let (set, runs) = (std::mem::take(&mut self.spilling).into_iter())
            .partition(|s| all || tick.saturating_sub(s.last) > SETS);
        self.spilling = runs;
        let set: Vec<Spill> = set;
        let Some(densities) = self.items.densities.clone().filter(|_| !set.is_empty()) else {
            return;
        };
        for s in set {
            self.spill_sets(s, &densities);
        }
    }

    /// A puddle sets where it lies: down to where it is solid its heat goes into what it lies on.
    fn spill_sets(&mut self, spill: Spill, densities: &Densities) {
        let (table, alloys) = (densities.materials(), densities.alloys());
        let Spill { pool, landing, .. } = spill;
        let volume = pool.mass() / pool.bulk().bulk_density;
        let (wide, deep) = puddle(volume);
        let up = character::plumb(&self.world, landing.at);
        let off = if landing.normal.dot(up) > 0.5 {
            landing.normal
        } else {
            up
        };
        let at = landing.at + off * (0.5 * deep + 1e-3);
        let mut cold = pool.clone();
        let lost = (|| {
            let (solidus, _) = alloy_curve(&pool, table, alloys)?.melting()?;
            let hot = pool.enthalpy_j(table)?;
            cold.set_temperature_k(table, solidus.min(pool.temperature_k()))?;
            Some(hot - cold.enthalpy_j(table)?)
        })();
        let solid = lost.filter(|_| pool.mass() > SPLASH).and_then(|_| {
            let cell = shapes::cell_prism(DVec3::ZERO, wide, deep, SIDES, FaceSurface::Natural)?;
            let area = std::f64::consts::TAU * wide * (wide + deep);
            let mut node = CastingNode::new(cold, area, 1.0, AMBIENT_K, table, alloys)?;
            Some(node.finish(&[cell], volume, table, alloys)?.0)
        });
        let turn = DQuat::from_rotation_arc(DVec3::Z, off);
        let born = solid.and_then(|solid| {
            let body = super::solids::body_for_solid(&solid, at, turn, Some(densities))?;
            Some((solid, body))
        });
        let Some((solid, body)) = born else {
            // A splash, or nothing known of how it sets: it lies there as loose matter, all of it.
            self.lay(Item::Bulk(pool.into_bulk()), landing.at, turn);
            return;
        };
        let id = self.add_unlifted(body);
        self.solids.bodies.insert(id, solid);
        let lost = lost.unwrap_or(0.0).max(0.0);
        let on = landing.on.and_then(|on| self.solids.bodies.get_mut(&on));
        match on.and_then(|s| Some((densities.material(&s.material)?, s))) {
            Some((material, solid)) => book_surface_joules(solid, material, lost),
            None => self.heat_live.friction.dropped_j += lost,
        }
    }
}
