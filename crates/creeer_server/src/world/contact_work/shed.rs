//! Laying a hot blow's shed trapped phase (split from `lay.rs` for the
//! 400-line rule; G3.2 S7).

use super::*;

impl ServerWorld {
    /// Lays a hot blow's shed trapped phase (S7 compaction: slag squeezed
    /// out of a consolidating bloom) as loose droplets at `at`, each at
    /// the struck surface's temperature with its phase read from the
    /// phase's own melting interval — the droplets land, pool and freeze
    /// as ordinary bulk matter.
    pub(in crate::world) fn lay_shed_droplets(
        &mut self,
        shed: &[(String, f64)],
        at: DVec3,
        surface_k: f64,
    ) {
        let up = character::plumb(&self.world, at);
        let (side, _) = creeer_terrain::geology::deposits::tangent_frame(up);
        for (i, (name, kg)) in shed.iter().enumerate() {
            if *kg <= 0.0 {
                continue;
            }
            // The shed phase's row is required (the resolver only sheds
            // phases with one): a missing row refuses loudly here rather
            // than inventing density/cp/phase (LAWS 2, round-1 minor 3).
            let m = self
                .items
                .densities
                .as_ref()
                .and_then(|d| d.material(name))
                .unwrap_or_else(|| {
                    panic!("shed phase {name} has no material row: refusing to invent its density")
                });
            #[allow(clippy::cast_precision_loss)]
            let offset = 0.05 + 0.04 * i as f64;
            let bulk = Item::Bulk(Bulk::of(m, *kg, surface_k).with_grain(0.004));
            self.lay(
                bulk,
                at + side * offset + up * 0.02,
                DQuat::from_rotation_arc(DVec3::Z, up),
            );
        }
    }
}
