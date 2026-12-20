//! Friction heat onto solids (G3.2 step 2): each world step's sliding-contact work
//! (`World::drain_friction_heat`) is booked into the surface shells of the two bodies it
//! heats, split by thermal effusivity (`creeer_sim::heat_state::contact`). A body that is not
//! a solid (terrain, avatars, items without a solid record) has no `SolidHeat` here, so its
//! share is dropped and counted in [`FrictionHeat::dropped_j`].

use super::*;
use creeer_sim::heat_state::{book_surface_joules, contact_share, effusivity};

/// The friction heat the server drained, and where it went (joules).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct FrictionHeat {
    /// Work the physics drained this world (all steps).
    pub(super) drained_j: f64,
    /// Joules booked onto solid surface shells.
    pub(super) booked_j: f64,
    /// Joules of pairs with a body that is not a solid with a material row (dropped).
    pub(super) dropped_j: f64,
}

impl ServerWorld {
    /// Books this step's friction work into the surface shells of the solids it heats.
    pub(super) fn book_friction_heat(&mut self) {
        let pairs: Vec<(usize, Option<usize>, f64)> = self.world.drain_friction_heat().collect();
        for (a, b, q) in pairs {
            self.heat_live.friction.drained_j += q;
            let solid_a = self.friction_partner(a);
            let solid_b = b.and_then(|b| self.friction_partner(b));
            let Some(((id_a, e_a), (id_b, e_b))) = solid_a.zip(solid_b) else {
                // One side is not a solid with a material row: its share is
                // dropped, but the solid side still slid - the gate closes
                // while that contact is active (`heat_inward.rs`).
                if let Some((id_a, _)) = solid_a {
                    self.heat_live.inward.record_slid(id_a);
                }
                if let Some((id_b, _)) = solid_b {
                    self.heat_live.inward.record_slid(id_b);
                }
                self.heat_live.friction.dropped_j += q;
                continue;
            };
            // The sliding pair: heat stays in the surfaces while they touch.
            self.heat_live.inward.record_pair(id_a, id_b);
            let q_a = q * contact_share(e_a, e_b);
            self.book_surface(id_a, q_a);
            self.book_surface(id_b, q - q_a);
        }
    }

    /// The entity of body `index` if it is a solid with a material row, and that material's
    /// effusivity at the solid's surface temperature.
    fn friction_partner(&self, index: usize) -> Option<(EntityId, f64)> {
        let id = *self.ids().get(index)?;
        let solid = self.solids.bodies.get(&id)?;
        let material = self.items.densities.as_ref()?.material(&solid.material)?;
        Some((id, effusivity(material, solid.heat.surface_k)))
    }

    /// Adds `joules` to solid `id`'s surface shell.
    fn book_surface(&mut self, id: EntityId, joules: f64) {
        let Some(densities) = self.items.densities.as_ref() else {
            return;
        };
        let Some(solid) = self.solids.bodies.get_mut(&id) else {
            return;
        };
        let Some(material) = densities.material(&solid.material) else {
            return;
        };
        book_surface_joules(solid, material, joules);
        self.heat_live.friction.booked_j += joules;
    }
}

#[cfg(test)]
#[path = "friction_heat_tests.rs"]
mod friction_heat_tests;
