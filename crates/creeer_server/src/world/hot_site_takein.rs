//! Fuel laid on a bed joins it by hand: a lump of charcoal laid on or let
//! fall onto burning fuel must join it with its own mass, temperature and
//! size, by touching it, through the ordinary put-down and let-go commands,
//! for any matter that burns. No command of its own: the join follows the
//! matter touching the bed, never which tool or hand laid it there (LAWS 7).
//! The lump becomes one more lump of the bed's own hearth, so it burns
//! where it lies as the fire spreads to it; its mass, temperature, moisture
//! and char ride with it, and the bed's write-back carries the mass up
//! (Law 3: nothing vanishes, nothing comes from nothing).

use super::ignition::{MAX_EMBER_THICK_M, spark_catch_eligible};
use super::*;
use creeer_net::entity::EntityId;
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::hearth::HearthLump;
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::Item;

/// One laid fuel body: its id, mass, heat state and burnable row's name.
struct Laid {
    id: EntityId,
    mass_kg: f64,
    heat: SolidHeat,
    row_name: String,
    radius_m: f64,
}

impl ServerWorld {
    /// `id` as loose burnable matter a fire takes in: a solid piece or solid
    /// of a material that burns, not held, not bonded into a structure, not
    /// rooted.
    fn laid_fuel(
        &self,
        id: EntityId,
        densities: &creeer_sim::items::kit::Densities,
    ) -> Option<Laid> {
        if self.carrying.values().any(|c| c.load == id) {
            return None;
        }
        if self
            .solids
            .bonds
            .iter()
            .any(|b| b.stem == id || b.branch == id)
        {
            return None;
        }
        if self.is_rooted_root(self.compound_root_of(id)) {
            return None;
        }
        let (mass, heat, row_name): (f64, SolidHeat, String) =
            if let Some(solid) = self.solids.bodies.get(&id) {
                let row = densities.material(&solid.material)?;
                let Some(re) = row.reaction.as_ref() else {
                    return None;
                };
                if spark_catch_eligible(solid, re) {
                    return None;
                }
                (solid.mass(), solid.heat, solid.material.clone())
            } else if let Some(Item::Piece(p, inside)) = self.items.bodies.get(&id) {
                if !inside.is_empty() || p.wall > 0.0 {
                    return None;
                }
                let row = densities.material(&p.material)?;
                let Some(re) = row.reaction.as_ref() else {
                    return None;
                };
                if re.born_char >= 0.5
                    && re.ignition_surface.is_finite()
                    && p.form.extents()[2] <= MAX_EMBER_THICK_M
                {
                    return None;
                }
                (p.mass(), SolidHeat::born(Some(row)), p.material.clone())
            } else {
                return None;
            };
        if !(mass.is_finite() && mass > 0.0) {
            return None;
        }
        let row = densities.material(&row_name)?;
        let radius_m = equiv_radius(mass, row.density).max(1e-6);
        Some(Laid {
            id,
            mass_kg: mass,
            heat,
            row_name,
            radius_m,
        })
    }

    /// Takes every laid fuel touching a bed into that bed's live site, each
    /// with its own mass, temperature and size.
    pub(super) fn take_in_laid_fuel(&mut self) {
        let Some(densities) = self.items.densities.clone() else {
            return;
        };
        let beds: Vec<EntityId> = self.hot.entries.iter().map(|e| e.bed).collect();
        let mut joins: Vec<(EntityId, Laid)> = Vec::new();
        for bed in beds {
            for other in self.touch_set(bed) {
                if other == bed {
                    continue;
                }
                if let Some(laid) = self.laid_fuel(other, &densities) {
                    joins.push((bed, laid));
                }
            }
        }
        for (bed, laid) in joins {
            self.join_laid_fuel(bed, laid, &densities);
        }
    }

    /// `laid` into burning bed `bed`'s site hearth, as its own lump.
    fn join_laid_fuel(
        &mut self,
        bed: EntityId,
        laid: Laid,
        densities: &creeer_sim::items::kit::Densities,
    ) {
        let Some(row) = densities.material(&laid.row_name).cloned() else {
            return;
        };
        let Some(idx) = self.hot.entries.iter().position(|e| e.bed == bed) else {
            return;
        };
        let mut heat = laid.heat;
        if !heat.valid() {
            heat = SolidHeat::born(Some(&row));
        }
        let lump = FuelLump::new(laid.mass_kg, &heat, &row, laid.radius_m);
        let w = {
            let e = &mut self.hot.entries[idx];
            e.site.hearth.lumps.push(HearthLump {
                lump,
                radius_m: laid.radius_m,
                radiation_area_m2: 0.0,
                velocity_scale: 1.0,
            });
            e.written()
        };
        self.write_site_back(w, densities);
        let id = laid.id;
        if self.items.bodies.contains_key(&id) {
            self.remove_item(id);
        } else {
            self.remove_entity(id);
        }
    }
}
