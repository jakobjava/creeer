//! Player vessel pouring (G3.2): tipping any held hollow vessel carrying
//! partly molten bulk matter, the melt leaves over the lowest point of the
//! held vessel's rim, falls freely under gravity and goes into whatever open
//! vessel or mould cavity is under that point; what misses lands on the floor
//! or the thing below, loses its heat there and stays as solid metal, mass
//! and energy balanced exactly ([`creeer_sim::items::pour::drain`] moves the
//! matter, Torricelli over the lip).
//!
//! No vessel IDs or item names appear here (LAWS 1, 2, 7): eligibility comes
//! strictly from geometry (`Piece::inside`, the cavity's top face as the rim,
//! the lowest rim point as the lip), liquid phase (`phase_fraction_solid <
//! 1.0`), tilt (the free surface above the lip) and what lies under the
//! stream. Nothing is snapped and nothing helps from a distance: the melt
//! lands where it lands, and the player must hold the pot over the mould.
//! The pulse duration is server-authoritative so a client cannot forge
//! arbitrary drain steps.

use super::*;
use creeer_math::glam::DVec3;
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::AMBIENT_K;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::pour::{DrainParams, drain};
use creeer_sim::items::{Bulk, Form, Item};
use super::pour_geo::{PourStream, pour_stream};

/// Server-authoritative duration of one player pour pulse (s).
pub const POUR_PULSE_S: f64 = 0.25;
/// Discharge coefficient for a tipped foundry lip (research §1.8 band 0.6–0.9).
const LIP_DISCHARGE: f64 = 0.8;
/// Gas-lock fill fraction for a sealed cavity (unused for open vessels).
const SEALED_FILL_FRACTION: f64 = 0.9;
/// Melting-content share at which non-melting tail constituents start draining.
const RETAINED_FRACTION: f64 = 0.1;
/// How finely the falling stream is sampled on its way down (s).
pub(super) const STREAM_DT_S: f64 = 0.005;
/// Lip area constant share of the vessel's smallest inner side (pour width).

/// Inner block dimensions (m) of a hollow vessel piece, if hollow.
pub(super) fn inner_dims(item: &Item) -> Option<DVec3> {
    let Item::Piece(piece, _) = item else {
        return None;
    };
    let Form::Block { size } = piece.form else {
        return None;
    };
    let inner = size - DVec3::splat(2.0 * piece.wall);
    (piece.wall > 0.0 && inner.min_element() > 0.0).then_some(inner)
}

/// First positive-mass bulk index in a container's contents.
fn first_bulk_index(items: &[Item]) -> Option<usize> {
    items
        .iter()
        .position(|i| matches!(i, Item::Bulk(b) if b.mass > 0.0))
}

impl ServerWorld {
    /// Pours one server-authoritative pulse: the held hollow vessel tips, its
    /// melt leaves over the lowest point of its rim, falls freely under
    /// gravity and lands where it lands — into whatever open vessel or mould
    /// cavity is under that point, or on the floor or the thing below, where
    /// it loses its heat and stays as solid metal.
    ///
    /// # Errors
    /// Plain-English refusal: down, nothing molten in hand, the melt frozen in
    /// the pot, the pot not tilted enough to spill, nothing to receive under
    /// the stream ("not over the mould"), or a full destination cavity.
    pub(super) fn pour(&mut self, by: EntityId, target: EntityId) -> Result<(), String> {
        let avatar_i = self.index(by).ok_or("no such avatar")?;
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        let source_id = self.carried(by).ok_or("nothing in hand to pour from")?;
        if source_id == target {
            return Err("cannot pour into itself".into());
        }
        let densities = self
            .items
            .densities
            .clone()
            .ok_or("no material data loaded")?;
        let table = densities.materials();

        // Validate the held vessel and its molten charge.
        let src_item = self
            .items
            .bodies
            .get(&source_id)
            .ok_or("what you hold is not a vessel")?;
        let src_inner = inner_dims(src_item).ok_or("what you hold is not a hollow vessel")?;
        let Item::Piece(_, src_inside) = src_item else {
            unreachable!("inner_dims verified Item::Piece");
        };
        let src_bulk_idx = first_bulk_index(src_inside).ok_or("what you hold is empty")?;
        let Item::Bulk(src_bulk) = &src_inside[src_bulk_idx] else {
            unreachable!("first_bulk_index verified Item::Bulk");
        };
        if src_bulk.phase_fraction_solid >= 1.0 {
            return Err("the melt is frozen in the pot".into());
        }
        if !src_bulk.bulk_density.is_finite() || src_bulk.bulk_density <= 0.0 {
            return Err("what you hold has no valid density".into());
        }
        let src_bulk = src_bulk.clone();

        // The held vessel's pose: where its rim is, and how it is tilted.
        let src_i = self.index(source_id).ok_or("what you hold has no body")?;
        let sb = &self.world.bodies[src_i].structure;
        let centre = sb.position[0];
        let turn = sb.orientation[0];
        let up = character::plumb(&self.world, centre);
        let g = self
            .world
            .planet
            .as_ref()
            .map_or(9.806_65, |p| p.acceleration(centre).length());
        let liquid_m3 = src_bulk.mass / src_bulk.bulk_density;
        let Some(stream) = pour_stream(centre, turn, src_inner, liquid_m3, up, LIP_DISCHARGE, g)
        else {
            return Err("the pot is not tilted enough to pour".into());
        };

        // Where the stream falls: sampled under gravity until it lands.
        let (landing, thing_below) = self.stream_landing(&stream, up, g, src_i, source_id, avatar_i);
        let local_src = turn.conjugate() * (landing - centre);
        if local_src.abs().x <= src_inner.x * 0.5 + 1e-9
            && local_src.abs().y <= src_inner.y * 0.5 + 1e-9
            && local_src.abs().z <= src_inner.z * 0.5 + 1e-9
        {
            return Err("cannot pour into itself".into());
        }
        let receptacle = self.cavity_at(landing, source_id);

        // The pour must be over a mould or an open vessel: some cavity along
        // the stream's path, or under its landing point.
        if receptacle.is_none()
            && !self.over_mould(stream.lip, source_id)
            && !self.stream_passes_a_cavity(&stream, up, g, source_id)
        {
            return Err("not over the mould".into());
        }

        let dst = receptacle.and_then(|id| {
            let item = self.items.bodies.get(&id)?;
            Some((id, inner_dims(item)?))
        });
        let mut source = LiquidPool::from_bulk(src_bulk.clone());
        let mut dst_id: Option<EntityId> = None;
        let mut dst_bulk_idx: Option<usize> = None;
        let mut receptacle_out: Option<Bulk> = None;
        let mut spill_out: Option<Bulk> = None;
        let mut moved_kg = 0.0;
        match dst {
            Some((id, dst_inner)) => {
                dst_id = Some(id);
                let dst_item = self.items.bodies.get(&id).ok_or("no such vessel")?;
                let Item::Piece(_, dst_inside) = dst_item else {
                    unreachable!("inner_dims verified Item::Piece");
                };
                dst_bulk_idx = first_bulk_index(dst_inside);
                let dst_capacity_m3 = dst_inner.x * dst_inner.y * dst_inner.z;
                let mut receptacle_pool = match dst_bulk_idx {
                    Some(idx) => {
                        let Item::Bulk(b) = &dst_inside[idx] else {
                            unreachable!("first_bulk_index verified Item::Bulk");
                        };
                        LiquidPool::from_bulk(b.clone())
                    }
                    None => LiquidPool::from_bulk(Bulk {
                        mass: 0.0,
                        composition: Vec::new(),
                        temperature: AMBIENT_K,
                        specific_heat: 0.0,
                        grain: 0.0,
                        bulk_density: src_bulk.bulk_density,
                        phase_fraction_solid: 0.0,
                    }),
                };
                let params = drain_params(&src_inner, &stream, dst_capacity_m3, g);
                let moved = drain(&mut source, &mut receptacle_pool, table, &params);
                if moved <= 0.0 {
                    let occupied_m3 = if receptacle_pool.mass() > 0.0
                        && receptacle_pool.bulk().bulk_density > 0.0
                    {
                        receptacle_pool.mass() / receptacle_pool.bulk().bulk_density
                    } else {
                        0.0
                    };
                    if occupied_m3 >= dst_capacity_m3 - 1e-12 {
                        return Err("the vessel is full".into());
                    }
                    return Err("nothing poured".into());
                }
                moved_kg = moved;
                receptacle_out = Some(receptacle_pool.into_bulk());
            }
            None => {
                // Misses run on the floor or the thing below: the melt spills
                // there, loses its heat to what it lands on and stays solid.
                let params = drain_params(&src_inner, &stream, 1e9, g);
                let mut spill = LiquidPool::from_bulk(Bulk {
                    mass: 0.0,
                    composition: Vec::new(),
                    temperature: AMBIENT_K,
                    specific_heat: 0.0,
                    grain: 0.0,
                    bulk_density: src_bulk.bulk_density,
                    phase_fraction_solid: 0.0,
                });
                let moved = drain(&mut source, &mut spill, table, &params);
                if moved <= 0.0 {
                    return Err("nothing poured".into());
                }
                moved_kg = moved;
                spill_out = Some(spill.into_bulk());
            }
        }

        // Write the source pool back into the held vessel.
        let src_out = source.into_bulk();
        if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&source_id) {
            if src_out.mass <= 1e-12 {
                inside.remove(src_bulk_idx);
            } else {
                inside[src_bulk_idx] = Item::Bulk(src_out);
            }
        }
        if let Some(id) = dst_id {
            if let Some(dst_out) = receptacle_out {
                if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&id) {
                    match dst_bulk_idx {
                        Some(idx) => inside[idx] = Item::Bulk(dst_out),
                        None => inside.push(Item::Bulk(dst_out)),
                    }
                }
            }
        }
        if let Some(spill) = spill_out {
            self.spill_solid(spill, landing, thing_below, &densities)?;
        }

        // Update the touched bodies' solver masses and wake them so cooling/casting ticks see the change.
        let mut touched = vec![source_id];
        if let Some(id) = dst_id {
            touched.push(id);
        }
        for id in touched {
            let mass = self.items.bodies[&id].mass();
            if let Some(i) = self.index(id) {
                let body = &mut self.world.bodies[i];
                body.solver.set_mass(&mut body.structure, 0, mass);
                body.wake();
            }
        }

        // Refresh inventories for holder and anyone inspecting either vessel.
        self.items.changed.insert(by);
        let lookers: Vec<EntityId> = self
            .items
            .open
            .iter()
            .filter(|(_, c)| **c == source_id || dst_id.is_some_and(|d| **c == d))
            .map(|(a, _)| *a)
            .collect();
        self.items.changed.extend(lookers);
        self.items.notes.push((by, "poured molten matter".into()));
        self.note_stream(by, &stream, landing, moved_kg, src_bulk.temperature);
        Ok(())
    }


}

/// Drain params for one pulse from the held vessel's stream geometry.
fn drain_params(src_inner: &DVec3, stream: &PourStream, capacity_m3: f64, g: f64) -> DrainParams {
    let min_side = src_inner.min_element();
    let lip_area_m2 = (min_side * 0.15) * (min_side * 0.05);
    DrainParams {
        discharge: LIP_DISCHARGE,
        lip_area_m2,
        gravity_m_s2: g,
        head_m: stream.head_m,
        dt_s: POUR_PULSE_S,
        capacity_m3,
        vented: true,
        sealed_fill_fraction: SEALED_FILL_FRACTION,
        retained_fraction: RETAINED_FRACTION,
    }
}

#[cfg(test)]
#[path = "pour_cmd_tests.rs"]
mod pour_cmd_tests;
