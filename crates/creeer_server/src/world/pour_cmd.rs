//! Player vessel-to-vessel pouring (G3.2): tipping any held hollow vessel
//! carrying partly molten bulk matter into any reached hollow vessel or mould
//! cavity via [`creeer_sim::items::pour::drain`] (Torricelli gravity drain),
//! conserving mass, composition, and enthalpy.
//!
//! No vessel IDs or item names appear here (LAWS 1, 2, 7): eligibility comes
//! strictly from geometry (`Piece::inside`), liquid phase
//! (`phase_fraction_solid < 1.0`), reach (`creeer_sim::reach::REACH`), and
//! sight past the ground. The pulse duration is server-authoritative so a
//! client cannot forge arbitrary drain steps.

use super::*;
use creeer_net::entity::EntityId;
use creeer_sim::heat_state::AMBIENT_K;
use creeer_sim::items::pool::LiquidPool;
use creeer_sim::items::pour::{DrainParams, drain};
use creeer_sim::items::{Bulk, Form, Item};
use creeer_sim::reach;

/// Server-authoritative duration of one player pour pulse (s).
pub(super) const POUR_PULSE_S: f64 = 0.25;
/// Discharge coefficient for a tipped foundry lip (research §1.8 band 0.6–0.9).
const LIP_DISCHARGE: f64 = 0.8;
/// Gas-lock fill fraction for a sealed cavity (unused for open vessels).
const SEALED_FILL_FRACTION: f64 = 0.9;
/// Melting-content share at which non-melting tail constituents start draining.
const RETAINED_FRACTION: f64 = 0.1;
/// Surface tolerance when checking ground occlusion (m).
const SIGHT_MARGIN_M: f64 = 0.05;

/// Inner block dimensions (m) of a hollow vessel piece, if hollow.
fn inner_dims(item: &Item) -> Option<DVec3> {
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
    /// Pours one server-authoritative pulse from the hollow vessel avatar `by`
    /// holds into the reached hollow vessel `target`.
    ///
    /// # Errors
    /// Plain-English refusal when the player is down, holds nothing hollow or
    /// molten, aims out of reach / out of sight / at something solid, or when
    /// the destination cavity is full.
    pub(super) fn pour(&mut self, by: EntityId, target: EntityId) -> Result<(), String> {
        let avatar_i = self.index(by).ok_or("no such avatar")?;
        if self.people.get(&by).is_some_and(people::Person::fallen) {
            return Err("down".into());
        }
        let source_id = self.carried(by).ok_or("nothing in hand to pour from")?;
        if source_id == target {
            return Err("cannot pour into itself".into());
        }
        let target_i = self.index(target).ok_or("no such target")?;
        let densities = self
            .items
            .densities
            .clone()
            .ok_or("no material data loaded")?;
        let table = densities.materials();

        // Reach and ground line-of-sight from the player's hands and eye.
        let (hands, eye, gravity) = {
            let s = &self.world.bodies[avatar_i].structure;
            let centre = s.position[0];
            let up = character::plumb(&self.world, centre);
            let g = self
                .world
                .planet
                .as_ref()
                .map_or(9.806_65, |p| p.acceleration(centre).length());
            (reach::hands(centre, up), reach::eye(centre, up), g)
        };
        let (target_pos, surface_dist) = {
            let tb = &self.world.bodies[target_i];
            let ts = &tb.structure;
            let dist = tb
                .shapes
                .iter()
                .map(|(n, sh)| {
                    sh.distance(ts.position[*n], ts.orientation[*n], hands)
                        .max(0.0)
                })
                .fold(f64::INFINITY, f64::min);
            (ts.position[0], dist)
        };
        if surface_dist > reach::REACH {
            return Err(format!("beyond reach ({} m)", reach::REACH));
        }
        let to_target = target_pos - eye;
        if let Some(_hit) = self.world.ground_ray(
            eye,
            to_target,
            (to_target.length() - SIGHT_MARGIN_M).max(0.0),
        ) {
            return Err("behind the ground".into());
        }

        // Validate source vessel and molten bulk charge.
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
            return Err("what you hold is not molten".into());
        }
        if !src_bulk.bulk_density.is_finite() || src_bulk.bulk_density <= 0.0 {
            return Err("what you hold has no valid density".into());
        }

        // Validate destination vessel cavity.
        let dst_item = self
            .items
            .bodies
            .get(&target)
            .ok_or("target is not a vessel")?;
        let dst_inner = inner_dims(dst_item).ok_or("target is not a hollow vessel")?;
        let Item::Piece(_, dst_inside) = dst_item else {
            unreachable!("inner_dims verified Item::Piece");
        };
        let dst_bulk_idx = first_bulk_index(dst_inside);
        let dst_capacity_m3 = dst_inner.x * dst_inner.y * dst_inner.z;

        let mut source = LiquidPool::from_bulk(src_bulk.clone());
        let mut receptacle = match dst_bulk_idx {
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

        // Hydrostatic head and spout area derived strictly from source geometry.
        let floor_area = (src_inner.x * src_inner.z).max(1e-9);
        let liquid_vol = src_bulk.mass / src_bulk.bulk_density;
        let head_m = (liquid_vol / floor_area).clamp(0.0, src_inner.y);
        let min_side = src_inner.min_element();
        let lip_area_m2 = (min_side * 0.15) * (min_side * 0.05);
        let params = DrainParams {
            discharge: LIP_DISCHARGE,
            lip_area_m2,
            gravity_m_s2: gravity,
            head_m,
            dt_s: POUR_PULSE_S,
            capacity_m3: dst_capacity_m3,
            vented: true,
            sealed_fill_fraction: SEALED_FILL_FRACTION,
            retained_fraction: RETAINED_FRACTION,
        };

        let moved_kg = drain(&mut source, &mut receptacle, table, &params);
        if moved_kg <= 0.0 {
            let occupied_m3 = if receptacle.mass() > 0.0 && receptacle.bulk().bulk_density > 0.0 {
                receptacle.mass() / receptacle.bulk().bulk_density
            } else {
                0.0
            };
            if occupied_m3 >= dst_capacity_m3 - 1e-12 {
                return Err("the vessel is full".into());
            }
            return Err("nothing poured".into());
        }

        // Write updated pools back into both vessels.
        let src_out = source.into_bulk();
        let dst_out = receptacle.into_bulk();
        if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&source_id) {
            if src_out.mass <= 1e-12 {
                inside.remove(src_bulk_idx);
            } else {
                inside[src_bulk_idx] = Item::Bulk(src_out);
            }
        }
        if let Some(Item::Piece(_, inside)) = self.items.bodies.get_mut(&target) {
            match dst_bulk_idx {
                Some(idx) => inside[idx] = Item::Bulk(dst_out),
                None => inside.push(Item::Bulk(dst_out)),
            }
        }

        // Update both bodies' solver masses and wake them so cooling/casting ticks see the change.
        for id in [source_id, target] {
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
            .filter(|(_, c)| **c == source_id || **c == target)
            .map(|(a, _)| *a)
            .collect();
        self.items.changed.extend(lookers);
        self.items.notes.push((by, "poured molten matter".into()));
        Ok(())
    }
}

#[cfg(test)]
#[path = "pour_cmd_tests.rs"]
mod pour_cmd_tests;
