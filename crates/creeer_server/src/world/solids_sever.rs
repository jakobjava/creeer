//! Server commit of structural severances (ADR-0059, plan step 5): the
//! pure sim tick decides which bonds a load severs; this helper applies
//! them and commits immediately — the contract the tick's cell-pair keys
//! rely on (any geometric cut renumbers cells and clears the marks).
//! The tick wiring in `step` (`solid_tick.rs`) calls this per awake
//! compound root every tick; nothing else runs it.

use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::solid::{SolidBody, SolidCut};

impl ServerWorld {
    /// Runs the structural tick on solid `id` under body-local loads
    /// (`weight_n` along `axis`, acting at `load_at`) and commits the
    /// severances at once. Returns the fragment count committed, or 0
    /// when there is no solid, no material law, or nothing severs. The
    /// per-station tick prices through [`Self::commit_severance_set`];
    /// this whole-solid sweep is pinned by the sever tests.
    #[allow(dead_code)]
    pub(super) fn commit_structural_severances(
        &mut self,
        id: EntityId,
        weight_n: f64,
        load_at: DVec3,
        axis: DVec3,
    ) -> usize {
        let Some(solid) = self.solids.bodies.get(&id).cloned() else {
            return 0;
        };
        let Some(law) = self
            .items
            .densities
            .as_ref()
            .and_then(|d| d.law_for_solid(&solid))
        else {
            return 0;
        };
        let severances = solid.structural_severances(&law, weight_n, load_at, axis);
        if severances.is_empty() {
            return 0;
        }
        self.commit_severance_set(id, solid, severances)
    }

    /// Applies severances derived on `solid`'s current cells and commits at
    /// once: the shared commit every load path funnels through, so a bond
    /// never commits twice (one owner per bond per step prices it first).
    pub(super) fn commit_severance_set(
        &mut self,
        id: EntityId,
        mut solid: SolidBody,
        severances: Vec<creeer_sim::solid::Severance>,
    ) -> usize {
        for sev in severances {
            let applied = solid.apply(SolidCut::Sever {
                a: sev.bond.0,
                b: sev.bond.1,
            });
            debug_assert!(applied.changed && applied.removed_volume == 0.0);
        }
        // No geometric cut intervenes: commit while severed keys name the
        // same cells they were derived from.
        self.commit_solid(id, solid, None)
    }
}
