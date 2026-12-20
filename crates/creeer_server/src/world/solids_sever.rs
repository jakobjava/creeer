//! Server commit of structural severances (ADR-0059, plan step 5): the
//! pure sim tick decides which bonds a load severs; this helper applies
//! them and commits immediately — the contract the tick's cell-pair keys
//! rely on (any geometric cut renumbers cells and clears the marks).
//! The tick wiring in `step` (`solid_tick.rs`) calls this per awake
//! compound root every tick; nothing else runs it.

use super::*;
use creeer_math::glam::DVec3;
use creeer_sim::solid::SolidCut;

impl ServerWorld {
    /// Runs the structural tick on solid `id` under body-local loads
    /// (`weight_n` along `axis`, acting at `load_at`) and commits the
    /// severances at once. Returns the fragment count committed, or 0
    /// when there is no solid, no material law, or nothing severs.
    pub(super) fn commit_structural_severances(
        &mut self,
        id: EntityId,
        weight_n: f64,
        load_at: DVec3,
        axis: DVec3,
    ) -> usize {
        let Some(mut solid) = self.solids.bodies.get(&id).cloned() else {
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
        eprintln!("DBG sev count={} law={law:?} w={weight_n} load={load_at:?} axis={axis:?}", severances.len());
        if severances.is_empty() {
            return 0;
        }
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
