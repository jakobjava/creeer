//! A piece of fuel laid on a heap of the same fuel becomes one more lump of it (ADR-0127), whoever laid
//! it there and however: what counts is that it lies in the heap. Its mass, heat, water and char go with
//! it, and the heap weighs that much more (law 3).
//!
//! What a heap cannot hold as a lump stays the body it is: another matter (a heap's books know one
//! fuel), a piece longer than the heap is high (it lies on the heap, not in it), a glowing ember (it
//! lights the side it lies at), and anything held or fastened.

use super::hot_site_registry::Entry;
use super::*;
use creeer_net::entity::EntityId;
use creeer_sim::fuel::{FuelLump, equiv_radius};
use creeer_sim::hearth::HearthLump;
use creeer_sim::heat_state::SolidHeat;
use creeer_sim::items::Item;
use creeer_sim::items::kit::Densities;

/// A piece of fuel to join a heap.
struct Laid {
    mass_kg: f64,
    heat: SolidHeat,
    /// Its longest side (m).
    longest_m: f64,
}

impl ServerWorld {
    /// Loose body `id` as a piece of the fuel `row_name`, if it is one.
    fn laid_fuel(&self, id: EntityId, row_name: &str, densities: &Densities) -> Option<Laid> {
        let solids = &self.solids;
        if self.carrying.values().any(|c| c.load == id)
            || solids.bonds.iter().any(|b| b.stem == id || b.branch == id)
            || self.is_rooted_root(self.compound_root_of(id))
            || self.embers.contains_key(&id)
        {
            return None;
        }
        let laid = if let Some(solid) = solids.bodies.get(&id) {
            let (lo, hi) = solid.bounds()?;
            (solid.material == row_name).then(|| Laid {
                mass_kg: solid.mass(),
                heat: solid.heat,
                longest_m: (hi - lo).max_element(),
            })?
        } else if let Some(Item::Piece(p, inside)) = self.items.bodies.get(&id) {
            if p.material != row_name || p.wall > 0.0 || !inside.is_empty() {
                return None;
            }
            Laid {
                mass_kg: p.mass(),
                heat: SolidHeat::born(densities.material(row_name)),
                longest_m: p.form.extents()[0],
            }
        } else {
            return None;
        };
        (laid.mass_kg > 0.0 && laid.mass_kg.is_finite() && laid.heat.valid()).then_some(laid)
    }

    /// Whether body `id`, `longest_m` long, lies in the heap of `entry` rather than on or beside it.
    fn lies_in(&self, id: EntityId, longest_m: f64, entry: &Entry) -> bool {
        let Some(heap) = entry.site.heap else {
            return false;
        };
        let (Some((at, _)), Some((bed, _))) = (self.pose(id), self.pose(entry.bed)) else {
            return false;
        };
        let cone = heap.cone(entry.site.bed_mass_kg());
        let up = bed.normalize();
        let off = at - bed;
        let high = off.dot(up);
        longest_m <= cone.height_m && high > 0.0 && (off - up * high).length() <= cone.radius_m
    }

    /// Takes every piece of fuel laid in a heap into it: into the first heap it lies in, and gone
    /// from the world before the next is looked at.
    pub(super) fn take_in_laid_fuel(&mut self, densities: &Densities) {
        for k in 0..self.hot.entries.len() {
            let entry = &self.hot.entries[k];
            let Some(row) = densities.material(&entry.bed_row) else {
                continue;
            };
            if entry.site.heap.is_none() {
                continue;
            }
            let joining: Vec<(EntityId, Laid)> = (self.touch_set(entry.bed).into_iter())
                .filter(|id| *id != entry.bed && *id != entry.solid)
                .filter_map(|id| Some((id, self.laid_fuel(id, &entry.bed_row, densities)?)))
                .filter(|(id, laid)| self.lies_in(*id, laid.longest_m, entry))
                .collect();
            if joining.is_empty() {
                continue;
            }
            let entry = &mut self.hot.entries[k];
            for (_, laid) in &joining {
                let radius_m = equiv_radius(laid.mass_kg, row.density);
                entry.site.hearth.lumps.push(HearthLump {
                    lump: FuelLump::new(laid.mass_kg, &laid.heat, row, radius_m),
                    radius_m,
                    // (Its share of the heap's skin: `Heap::shape`, each step.)
                    radiation_area_m2: 0.0,
                    velocity_scale: 1.0,
                });
            }
            let written = entry.written();
            self.write_site_back(written, densities);
            for (id, _) in joining {
                if self.remove_item(id).is_none() {
                    self.remove_entity(id);
                }
            }
        }
    }
}
