//! Mould-pool freezing in the player loop (G3.2 S6, ADR-0056 addendum):
//! the casting step beside the hot-site tick. A mould pool is discovered
//! from matter, never declared: a hollow piece (a container — `Piece::inside`,
//! a geometric property) holding a partly molten bulk, not currently a
//! hot-site member (matter in a fire is heated there, not freezing — the
//! hot-site membership cache is the one distinction, no kind flag). Its
//! cavity is the piece's inside box; its mould face is the piece's own
//! material row (effusivity from pack data). Each 10 Hz step advances the
//! pool's [`CastingNode`] by `dt`, writes the pool bulk back into the
//! piece, and at solid fraction 1 converts it through the ordinary solid
//! path (`body_for_solid` + `solids.bodies` + `add_unlifted`): the pool
//! bulk leaves the piece and the born casting enters the world at the
//! piece's pose, hot, to cool as any solid does.
//!
//! The mould is a hollow piece, its body a floor and four walls (ADR-0168): the casting is born on
//! that floor, as high as it filled the mould, and lies in it until it is taken out. No riser is
//! discovered (the sim node feeds one where geometry states it).

use super::heat_live::AMBIENT_PA;
use super::*;
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::AMBIENT_K;
use creeer_sim::items::casting::{CastingNode, effusivity_of, hot_vessel_loss_w};
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::{Bulk, Form, Item, Piece};
use creeer_sim::solid::{FaceSurface, shapes};
use std::collections::{BTreeMap, BTreeSet};

/// The charge/mould pool bulk inside a piece: the first positive-mass
/// bulk (the hot-site discovery's own pick, restated here so the two
/// registries read the same matter the same way).
fn pool_bulk(items: &[Item]) -> Option<&Bulk> {
    items.iter().find_map(|i| match i {
        Item::Bulk(b) if b.mass > 0.0 => Some(b),
        _ => None,
    })
}

fn pool_bulk_mut(items: &mut [Item]) -> Option<&mut Bulk> {
    items.iter_mut().find_map(|i| match i {
        Item::Bulk(b) if b.mass > 0.0 => Some(b),
        _ => None,
    })
}

/// One mould pool's cached freeze node and the pool bulk it last synced
/// (matter poured in or out changes the pool, not how long its mould has
/// been warming: a pour in many short pulses chills no more than one).
#[derive(Debug)]
struct CastEntry {
    node: CastingNode,
    charge: Bulk,
}

/// The world's mould-pool nodes, derived each call like the hot sites.
#[derive(Debug, Default)]
pub(super) struct Castings {
    entries: BTreeMap<EntityId, CastEntry>,
    /// Vessels lifted off a fire with their melt: as hot as it, no cold mould to it.
    warm: BTreeSet<EntityId>,
    /// When something was last poured into each (tick).
    poured: BTreeMap<EntityId, u64>,
}

/// What is in a mould is one casting once nothing more has come for so many ticks: the first of it
/// sets as it meets the cold wall, and what comes after melts into it.
const NO_MORE: u64 = 120;

impl Castings {
    pub(super) fn poured_into(&mut self, id: EntityId, tick: u64) {
        self.poured.insert(id, tick);
    }
}

impl ServerWorld {
    /// Whether `id` is a hollow mould piece currently holding a molten pool
    /// (or cached freeze node), so `lay_resting` never removes it from play.
    pub(super) fn casting_member(&self, id: EntityId) -> bool {
        self.casts.entries.contains_key(&id)
            || self.items.bodies.get(&id).is_some_and(|item| {
                let Item::Piece(piece, inside) = item else {
                    return false;
                };
                piece.inside().is_some()
                    && pool_bulk(inside)
                        .is_some_and(|b| b.mass > 0.0 && b.phase_fraction_solid < 1.0)
            })
    }

    /// One 10 Hz mould-pool step beside the hot-site tick (called from
    /// `step.rs` in the same every-sixth-tick island). Discovers mould
    /// pools, steps their freeze nodes, writes pools back, and births
    /// castings at solid fraction 1.
    pub(super) fn hot_casts_step(&mut self, dt: f64) {
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        // Discovery: hollow pieces holding a partly molten bulk, outside
        // the hot-site membership cache.
        let mut candidates: Vec<(EntityId, Piece, Bulk)> = Vec::new();
        for (id, item) in &self.items.bodies {
            let Item::Piece(piece, inside) = item else {
                continue;
            };
            if piece.inside().is_none() {
                continue;
            }
            let Some(charge) = pool_bulk(inside) else {
                continue;
            };
            let molten = charge.phase_fraction_solid < 1.0;
            if self.hot_site_member(*id) {
                if molten {
                    self.casts.warm.insert(*id);
                }
                continue;
            }
            // Poured together, the last of it may have set at once.
            if !molten && !self.casts.entries.contains_key(id) && !self.casts.warm.contains(id) {
                continue;
            }
            candidates.push((*id, piece.clone(), charge.clone()));
        }
        self.casts
            .entries
            .retain(|id, _| candidates.iter().any(|(c, _, _)| c == id));
        let members = &self.hot.members;
        (self.casts.warm)
            .retain(|id| members.contains(id) || candidates.iter().any(|(c, _, _)| c == id));
        for (id, piece, charge) in candidates {
            if self.casts_step_one(id, &piece, &charge, dt, &densities) {
                self.casts.entries.remove(&id);
                self.casts.warm.remove(&id);
            }
        }
    }

    /// Steps one mould pool; returns true when its casting was born (the
    /// caller drops the entry). False: still freezing (pool written
    /// back), unbuildable (no node — the pool simply never freezes here),
    /// or the spawn refused (the pool stays for a later step).
    fn casts_step_one(
        &mut self,
        id: EntityId,
        piece: &Piece,
        charge: &Bulk,
        dt: f64,
        densities: &creeer_sim::items::kit::Densities,
    ) -> bool {
        let (table, alloys) = (densities.materials(), densities.alloys());
        let Form::Block { size } = piece.form else {
            return false;
        };
        let inner = size - DVec3::splat(2.0 * piece.wall);
        if inner.min_element() <= 0.0 {
            return false;
        }
        let area = 2.0 * (inner.x * inner.y + inner.y * inner.z + inner.x * inner.z);
        let volume = inner.x * inner.y * inner.z;
        let Some(row) = densities.material(&piece.material) else {
            return false;
        };
        if let Some(entry) = self.casts.entries.get_mut(&id) {
            if entry.charge != *charge {
                *entry.node.pool_mut() = LiquidPool::from_bulk(charge.clone());
                entry.charge = charge.clone();
            }
        } else {
            let effusivity = effusivity_of(row, AMBIENT_K);
            let pool = LiquidPool::from_bulk(charge.clone());
            let Some(node) = CastingNode::new(pool, area, effusivity, AMBIENT_K, table, alloys)
            else {
                return false;
            };
            self.casts.entries.insert(
                id,
                CastEntry {
                    node,
                    charge: charge.clone(),
                },
            );
        }
        let at = self.pose(id).map(|(at, _)| at);
        let gravity = (at.zip(self.world.planet.as_ref()))
            .map_or(9.806_65, |(at, planet)| planet.acceleration(at).length());
        let step = {
            let entry = self.casts.entries.get_mut(&id).expect("the node was built");
            let step = if self.casts.warm.contains(&id) {
                let melt_k = charge.temperature;
                let watts = hot_vessel_loss_w(row, size, melt_k, AMBIENT_K, AMBIENT_PA, gravity);
                entry.node.give_up(watts, AMBIENT_K, dt, table, alloys)
            } else {
                entry.node.step(dt, table, alloys)
            };
            entry.charge = entry.node.pool().bulk().clone();
            step
        };
        // Write the stepped pool back into the mould piece (temperature,
        // phase, heat capacity — the bulk is the truth in saves).
        let stepped = self.casts.entries[&id].node.pool().bulk().clone();
        if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&id)
            && let Some(b) = pool_bulk_mut(inside)
        {
            *b = stepped.clone();
        }
        if let Some(i) = self.index(id) {
            let mass = self.items.bodies[&id].mass();
            let body = &mut self.world.bodies[i];
            body.solver.set_mass(&mut body.structure, 0, mass);
        }
        let poured = self.casts.poured.get(&id);
        if !step.frozen || poured.is_some_and(|last| self.tick.saturating_sub(*last) < NO_MORE) {
            return false;
        }
        self.casts.poured.remove(&id);
        // Freeze end: birth through the ordinary solid path.
        // (As much of the hollow as it filled, from its floor up.)
        let full = (stepped.volume() / volume).min(1.0);
        let filled = DVec3::new(inner.x, inner.y * full, inner.z);
        let Some(cell) = shapes::cell_box(DVec3::ZERO, filled * 0.5, FaceSurface::Natural) else {
            return false;
        };
        let Some(entry) = self.casts.entries.get_mut(&id) else {
            return false;
        };
        let Some((casting, _book)) = entry.node.finish(&[cell], volume * full, table, alloys)
        else {
            return false;
        };
        let Some((pos, turn)) = self.pose(id) else {
            return false;
        };
        let pos = pos + turn * DVec3::Y * (0.5 * (filled.y - inner.y));
        let Some(body) = super::solids::body_for_solid(&casting, pos, turn, Some(densities)) else {
            return false;
        };
        // The pool mass is the casting now: it leaves the piece whole.
        if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&id)
            && let Some(at) = inside
                .iter()
                .position(|i| matches!(i, Item::Bulk(b) if b.mass > 0.0))
        {
            inside.remove(at);
        }
        if let Some(i) = self.index(id) {
            let mass = self.items.bodies[&id].mass();
            let body = &mut self.world.bodies[i];
            body.solver.set_mass(&mut body.structure, 0, mass);
        }
        let born_id = self.add_unlifted(body);
        self.solids.bodies.insert(born_id, casting);
        true
    }
}

#[cfg(test)]
#[path = "hot_site_cast_fix_tests.rs"]
mod cast_fix_tests;
#[cfg(test)]
#[path = "hot_site_cast_tests.rs"]
mod cast_tests;
