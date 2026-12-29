//! A vice saved and restored (`vice.rs`): the VICE section (ADR-0149 addendum).

use super::*;

impl ServerWorld {
    /// The vices as a save keeps them (VICE, ADR-0149 addendum).
    pub(crate) fn saved_vices(&self) -> Vec<creeer_sim::save::SavedVice> {
        (self.vices.iter())
            .map(|v| creeer_sim::save::SavedVice {
                host: ((v.host.0).0, v.host.1),
                mouth: (v.mouth.position, v.mouth.rotation),
                measures: v.measures.clone(),
                parts: v.parts.iter().map(|id| id.0).collect(),
                open: v.open,
                holds: (v.holds.iter())
                    .map(|h| creeer_sim::save::SavedHeld {
                        id: h.id.0,
                        at: (h.at.position, h.at.rotation),
                        flat: (h.flat.position, h.flat.rotation),
                        revision: h.revision,
                    })
                    .collect(),
                grips: v.grips,
            })
            .collect()
    }

    /// The vices of `saved` back on their benches: gripped as they were, wound as they were.
    pub(crate) fn restore_vices(&mut self, saved: Vec<creeer_sim::save::SavedVice>) {
        let mut vices = Vec::new();
        for s in saved {
            let host = (EntityId(s.host.0), s.host.1);
            let Some(mouth_world) = self
                .node_pose(host)
                .map(|h| h * Frame64::new(s.mouth.0, s.mouth.1))
            else {
                // Its bench is gone: as a tick without the bench leaves it, what it held is free.
                for id in s.parts.iter().chain(s.holds.iter().map(|h| &h.id)) {
                    self.stands_fast(EntityId(*id), false);
                    self.changed.push(EntityId(*id));
                }
                continue;
            };
            let parts: Vec<EntityId> = s.parts.iter().map(|id| EntityId(*id)).collect();
            let holds: Vec<Held> = (s.holds.iter())
                .filter_map(|h| {
                    self.index(EntityId(h.id)).map(|_| Held {
                        id: EntityId(h.id),
                        at: Frame64::new(h.at.0, h.at.1),
                        flat: Frame64::new(h.flat.0, h.flat.1),
                        revision: h.revision,
                    })
                })
                .collect();
            let vice = Vice {
                host,
                mouth: Frame64::new(s.mouth.0, s.mouth.1),
                measures: s.measures,
                parts,
                open: s.open,
                holds,
                grips: s.grips,
                seen: Some(mouth_world),
            };
            for id in vice
                .parts
                .iter()
                .copied()
                .chain(vice.holds.iter().map(|h| h.id))
            {
                self.grips(&vice, id);
            }
            vices.push(vice);
        }
        self.vices = vices;
    }
}
