//! The fuel solids a live enclosure syncs heat back into (split from
//! `heat_live_enclosure.rs` for the 400-line law): the exact matching
//! `enclosure_live_step` applies, shared with the inward conduction stepper
//! that must not step the same matter twice.

use super::*;

impl ServerWorld {
    /// The fuel solids a live enclosure actually syncs heat back into this
    /// step, with the lump heat states it writes (the exact matching
    /// `enclosure_live_step` applies; one path, shared with the inward
    /// conduction stepper that must not step the same matter twice).
    pub(crate) fn enclosure_synced_states(
        &self,
    ) -> Vec<(EntityId, creeer_sim::heat_state::SolidHeat)> {
        let mut syncs: Vec<(EntityId, creeer_sim::heat_state::SolidHeat)> = Vec::new();
        for cluster in &self.heat_live.clusters {
            if cluster.registry.is_empty() {
                continue;
            }
            let lookup: Vec<(DVec3, EntityId)> =
                cluster.centres.iter().map(|(e, c)| (*c, *e)).collect();
            for enc in cluster.registry.enclosures() {
                let h = enc.hearth();
                for (centre, hl) in enc.centres().iter().zip(&h.lumps) {
                    if let Some(&(_, entity)) = lookup.iter().find(|(c, _)| c == centre) {
                        syncs.push((entity, hl.lump.heat_state()));
                    }
                }
            }
        }
        syncs
    }

    /// Just the entity ids of [`enclosure_synced_states`].
    pub(crate) fn enclosure_synced_entities(&self) -> Vec<EntityId> {
        self.enclosure_synced_states()
            .into_iter()
            .map(|(entity, _)| entity)
            .collect()
    }
}
