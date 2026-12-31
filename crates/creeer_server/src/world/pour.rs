//! What is molten runs out of whatever it is in, tipped far enough (G3.2, ADR-0168): in the hands,
//! let go of or knocked over alike, with no command for it. It leaves over the lowest corner of the
//! rim ([`super::pour_geo`]), falls under gravity and goes into the open vessel it meets, or runs
//! out on what else it meets ([`super::pour_spill`]). Nothing is aimed or helped: it lands where it
//! lands. Which vessels: any hollow piece with something partly molten in it.

use super::pour_geo::{Outflow, box_corners, outflow};
use super::*;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_net::message::{Heat, Hollow, Pouring};
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::pour::{DrainParams, drain};
use creeer_sim::items::{Bulk, Item};

/// The share of what melts, below which what does not melt runs out with it (the dregs).
const RETAINED_FRACTION: f64 = 0.1;
/// The falling stream is followed in steps so long (s), for so long at the most.
const FALL_STEP: f64 = 0.01;
const FALL_STEPS: u32 = 200;
/// Who looks into a vessel is told anew after so many ticks of running.
const TOLD_EVERY: u64 = 15;

/// Where a stream lands.
#[derive(Clone, Copy, Debug)]
pub(super) struct Landing {
    pub at: DVec3,
    pub normal: DVec3,
    /// On what (none: the ground), and whether in its hollow.
    pub on: Option<EntityId>,
    pub into: bool,
}

/// The molten thing in a vessel, and which of its contents that is.
fn molten(item: &Item) -> Option<(usize, &Bulk)> {
    let Item::Piece(_, inside) = item else {
        return None;
    };
    inside.iter().enumerate().find_map(|(k, i)| match i {
        Item::Bulk(b) if b.mass > 0.0 && b.phase_fraction_solid < 1.0 => Some((k, b)),
        _ => None,
    })
}

impl ServerWorld {
    /// Once a tick: whatever stands above the lip of what holds it runs out.
    pub(super) fn pours_step(&mut self) {
        self.streams.clear();
        let tipped: Vec<(EntityId, Outflow)> = (self.items.bodies.iter())
            .filter_map(|(id, item)| {
                let (_, melt) = molten(item)?;
                Some((*id, self.runs_out(*id, item, melt)?))
            })
            .collect();
        for (id, flow) in tipped {
            self.runs(id, &flow);
        }
        self.spills_settle(false);
    }

    /// The inside of `item` (m) if it is an open vessel.
    pub(super) fn inner_dims(&self, item: &Item) -> Option<DVec3> {
        let Item::Piece(piece, _) = item else {
            return None;
        };
        self.items.densities.as_ref()?.cavity(piece)
    }

    /// What runs out of `item` now, being body `id` and holding `melt`.
    fn runs_out(&self, id: EntityId, item: &Item, melt: &Bulk) -> Option<Outflow> {
        let inner = self.inner_dims(item)?;
        let (at, turn) = self.pose(id)?;
        let liquid = melt.mass * (1.0 - melt.phase_fraction_solid) / melt.bulk_density;
        if !liquid.is_finite() {
            return None;
        }
        let up = character::plumb(&self.world, at);
        let corners = box_corners(at, turn, inner * 0.5);
        outflow(corners, liquid, up, self.pull(at).length())
    }

    /// Gravity at `at` (m/s²).
    fn pull(&self, at: DVec3) -> DVec3 {
        (self.world.planet.as_ref()).map_or_else(
            || character::plumb(&self.world, at) * -9.806_65,
            |p| p.acceleration(at),
        )
    }

    /// One tick of what runs out of vessel `id`.
    fn runs(&mut self, id: EntityId, flow: &Outflow) {
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        let table = densities.materials();
        let pull = self.pull(flow.lip);
        let landing = self.falls(id, flow, pull);
        let into = (landing.on.filter(|_| landing.into))
            .and_then(|to| Some((to, self.inner_dims(self.items.bodies.get(&to)?)?)));
        let Some((k, melt)) = (self.items.bodies.get(&id)).and_then(molten) else {
            return;
        };
        let melt = melt.clone();
        let mut source = LiquidPool::from_bulk(melt.clone());
        let flows = |most_m3: f64| DrainParams {
            // (The opening's own flow, given as an area at the speed of its head.)
            discharge: 1.0,
            lip_area_m2: flow.m3_s / (2.0 * pull.length() * flow.head_m).sqrt(),
            gravity_m_s2: pull.length(),
            head_m: flow.head_m,
            dt_s: DT,
            capacity_m3: most_m3,
            vented: true,
            sealed_fill_fraction: 1.0,
            retained_fraction: RETAINED_FRACTION,
        };
        let mut puddle = 0.0;
        let mut moved = 0.0;
        if let Some((to, inner)) = into {
            let slot = self.receives(to, table);
            let mut there = LiquidPool::from_bulk(match (&self.items.bodies[&to], slot) {
                (Item::Piece(_, inside), Some(n)) => match &inside[n] {
                    Item::Bulk(b) => b.clone(),
                    _ => nothing_of(&melt),
                },
                _ => nothing_of(&melt),
            });
            moved = drain(
                &mut source,
                &mut there,
                table,
                &flows(inner.element_product()),
            );
            if moved > 0.0
                && let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&to)
            {
                let there = Item::Bulk(there.into_bulk());
                match slot {
                    Some(n) => inside[n] = there,
                    // (First: what a mould sets is the first loose matter in it.)
                    None => inside.insert(0, there),
                }
                self.weighs_anew(to);
                self.casts.poured_into(to, self.tick);
            }
        }
        if moved <= 0.0 {
            // Beside it, or it is full: it runs out there.
            let mut spilt = LiquidPool::from_bulk(nothing_of(&melt));
            moved = drain(&mut source, &mut spilt, table, &flows(f64::MAX));
            if moved <= 0.0 {
                return;
            }
            puddle = self.spills(id, spilt, &landing);
        }
        if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&id) {
            let left = source.into_bulk();
            if left.mass <= 1e-12 {
                inside.remove(k);
            } else {
                inside[k] = Item::Bulk(left);
            }
        }
        self.weighs_anew(id);
        self.told_of(id, into.map(|(to, _)| to));
        let colour = (melt.composition.iter())
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .and_then(|(m, _)| densities.colour(m));
        self.streams.push(Pouring {
            out_of: id,
            from: flow.lip,
            velocity: flow.velocity,
            to: landing.at,
            m3_s: moved / melt.bulk_density / DT,
            kelvin: melt.temperature,
            colour: colour.unwrap_or([128, 120, 110]),
            puddle,
        });
    }

    /// Which of what is in vessel `to` something molten poured in joins: loose matter that all melts.
    fn receives(&self, to: EntityId, table: &creeer_materials::MaterialTable) -> Option<usize> {
        let Item::Piece(_, inside) = &self.items.bodies[&to] else {
            return None;
        };
        let melts = |m: &str| table.get(m).is_some_and(|row| row.melting.is_some());
        inside.iter().position(|i| {
            matches!(i, Item::Bulk(b) if b.mass > 0.0 && b.composition.iter().all(|(m, _)| melts(m)))
        })
    }

    /// Where what runs out of `id` lands: followed as it falls, past who holds it.
    pub(super) fn falls(&self, id: EntityId, flow: &Outflow, pull: DVec3) -> Landing {
        let own = self.index(id);
        let along = |n: u32| {
            let t = f64::from(n) * FALL_STEP;
            flow.lip + flow.velocity * t + pull * (0.5 * t * t)
        };
        let mut from = flow.lip;
        for n in 1..=FALL_STEPS {
            let to = along(n);
            while (to - from).length_squared() > 1e-12 {
                let way = to - from;
                let Some(hit) = self.world.support_ray(from, way, way.length(), own) else {
                    break;
                };
                let on = (hit.body).and_then(|(i, _)| self.ids().get(i).copied());
                // (People are run past, not burnt: `docs/future-improvements.md`.)
                if on.is_none_or(|on| !self.people.contains_key(&on)) {
                    let into = self.hollow_about(hit.point, id);
                    return Landing {
                        at: into.map_or(hit.point, |(_, at)| at),
                        normal: hit.normal,
                        on: into.map(|(id, _)| id).or(on),
                        into: into.is_some(),
                    };
                }
                from = hit.point + way.normalize() * 1e-3;
                if (from - flow.lip).dot(way) >= (to - flow.lip).dot(way) {
                    break;
                }
            }
            from = to;
        }
        Landing {
            at: from,
            normal: -pull.normalize_or_zero(),
            on: None,
            into: false,
        }
    }

    /// The vessel other than `but` whose hollow `at` is in, and there, or as high as what is
    /// loose in it stands.
    fn hollow_about(&self, at: DVec3, but: EntityId) -> Option<(EntityId, DVec3)> {
        self.items.bodies.iter().find_map(|(id, item)| {
            let inner = self.inner_dims(item).filter(|_| *id != but)?;
            let (middle, turn) = self.pose(*id)?;
            let mut p = turn.inverse() * (at - middle);
            let within = (p.abs() - inner * 0.5).max_element() < 1e-3;
            let Item::Piece(_, inside) = item else {
                return None;
            };
            let full: f64 = (inside.iter())
                .map(|i| {
                    if let Item::Bulk(b) = i {
                        b.volume()
                    } else {
                        0.0
                    }
                })
                .sum();
            p.y = p.y.max(full / (inner.x * inner.z) - inner.y * 0.5);
            within.then(|| (*id, middle + turn * p))
        })
    }

    /// Body `id` weighs what it and what is in it weigh now.
    fn weighs_anew(&mut self, id: EntityId) {
        let mass = self.items.bodies[&id].mass();
        if let Some(i) = self.index(id) {
            let body = &mut self.world.bodies[i];
            body.solver.set_mass(&mut body.structure, 0, mass);
            body.wake();
        }
    }

    /// Who holds vessel `id`, or looks into it or `to`, is told what is in it, now and then.
    fn told_of(&mut self, id: EntityId, to: Option<EntityId>) {
        if !self.tick.is_multiple_of(TOLD_EVERY) {
            return;
        }
        let lookers = (self.items.open.iter()).filter(|(_, c)| **c == id || Some(**c) == to);
        let mut told: Vec<EntityId> = lookers.map(|(who, _)| *who).collect();
        told.extend((self.people.keys()).filter(|who| self.carried(**who) == Some(id)));
        self.items.changed.extend(told);
    }

    /// What `item` looks like from above, if it is a vessel: what is in it, levelled.
    pub(super) fn hollow_look(&self, item: &Item) -> Option<Hollow> {
        let inner = self.inner_dims(item)?;
        let Item::Piece(piece, inside) = item else {
            return None;
        };
        let d = self.items.densities.as_ref();
        // Each thing's volume, how hot it is, and what it mostly is.
        let of = |i: &Item| match i {
            Item::Bulk(b) => {
                let most = b.composition.iter().max_by(|x, y| x.1.total_cmp(&y.1))?;
                Some((b.volume(), b.temperature, most.0.clone()))
            }
            Item::Piece(p, _) => Some((p.mass() / d?.of(&p.material)?, 0.0, p.material.clone())),
            Item::Made(_) => None,
        };
        let things: Vec<(f64, f64, String)> = inside.iter().filter_map(of).collect();
        let most = things.iter().max_by(|a, b| a.0.total_cmp(&b.0));
        let volume: f64 = things.iter().map(|t| t.0).sum();
        // (To what is seen: no more of a change is told anew.)
        let full = (volume / (inner.x * inner.z)).min(inner.y);
        Some(Hollow {
            wall: piece.wall,
            full: (full * 4e3).round().max(0.0) / 4e3,
            colour: most.and_then(|t| d?.colour(&t.2)).unwrap_or([0; 3]),
            kelvin: (things.iter().map(|t| t.1).fold(0.0, f64::max) / 5.0).round() * 5.0,
        })
    }

    /// The vessels, and the glowing heaps, that look different from when this was last asked.
    pub fn vessels_changed(&mut self) -> Vec<EntityId> {
        let looks = |id: EntityId, i: &Item| match i {
            Item::Piece(_, inside) if !inside.is_empty() => {
                Some((self.hollow_look(i)?, Heat::default()))
            }
            Item::Bulk(b) => {
                let heat = self.heat_look(id, b);
                (!heat.slabs.is_empty()).then_some((Hollow::default(), heat))
            }
            _ => None,
        };
        let now: Vec<(EntityId, (Hollow, Heat))> = (self.items.bodies.iter())
            .filter_map(|(id, i)| Some((*id, looks(*id, i)?)))
            .collect();
        let was = std::mem::take(&mut self.vessels);
        let emptied = (was.keys()).filter(|id| !now.iter().any(|(n, _)| n == *id));
        let mut changed: Vec<EntityId> = emptied.copied().collect();
        changed.extend(
            (now.iter())
                .filter(|(id, l)| was.get(id) != Some(l))
                .map(|n| n.0),
        );
        self.vessels = now.into_iter().collect();
        changed
    }

    /// What runs out of vessels just now.
    pub fn streams(&self) -> &[Pouring] {
        &self.streams
    }
}

/// None yet of what `melt` is.
fn nothing_of(melt: &Bulk) -> Bulk {
    Bulk {
        mass: 0.0,
        composition: Vec::new(),
        ..melt.clone()
    }
}

#[cfg(test)]
#[path = "pour_tests.rs"]
mod tests;
