//! Powered circular sawbench cuts on editable solids (ADR-0046).
//! Split from solids.rs for the 400-line file limit; the depth law
//! here is the mech saw's own (audit M4, untouched by the solid-bug
//! fixes except for the bounded plane patch, M1).

use super::super::*;
use creeer_math::glam::DVec3;
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};

impl ServerWorld {
    /// Powered circular sawblade (`MechKind::Saw`) cutting: applies a real planar `SolidCut::Plane`
    /// in the sawblade's exact world plane, splitting off whatever plank/slab thickness is fed past
    /// the blade with conserved sawdust.
    pub(in crate::world) fn advance_saw_cuts(&mut self, hits: &[creeer_sim::mech_world::SawHit]) {
        for hit in hits {
            let id = EntityId(hit.entity);
            let Some(saw_part) = self.mech.world.part(hit.saw_id) else {
                continue;
            };
            let (blade_pos, blade_axis) = (
                saw_part.world_pos,
                saw_part.world_axis.normalize_or(DVec3::X),
            );
            let depth = {
                let entry = self.mech.saw_cuts.entry(id).or_default();
                *entry += hit.cut_depth;
                *entry
            };
            if depth < 0.04 {
                continue;
            }
            let Some((mut solid, align)) = self.ensure_solid(id) else {
                continue;
            };
            let Some(idx) = self.index(id) else {
                continue;
            };
            let s = &self.world.bodies[idx].structure;
            let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
            let inv = turn.conjugate();
            let plane_pt = inv * (blade_pos - pos);
            let plane_n = (inv * blade_axis).normalize_or(DVec3::X);
            let span = solid.bounds().map_or(0.3, |(lo, hi)| (hi - lo).length());
            let through = depth >= span * 0.45;
            // Bounded patch either way (M1): the through case is a patch
            // larger than the solid, not an infinite plane. The accumulated
            // depth law itself is the mech saw's own (M4, untouched here).
            let half = if through { span * 2.0 } else { depth.min(span) };
            let along = plane_n.any_orthonormal_vector();
            let res = solid.apply(SolidCut::Plane {
                point: plane_pt,
                normal: plane_n,
                kerf: 0.003,
                extent: Some(PlaneExtent {
                    center: plane_pt,
                    along,
                    half_along: half,
                    across: plane_n.cross(along),
                    half_across: half,
                }),
                surface: FaceSurface::CutWood,
            });
            if !res.changed {
                continue;
            }
            let dust_mass = res.removed_volume * solid.density;
            let mat = solid.material.clone();
            let density = solid.density;
            if dust_mass > 1e-4 {
                self.lay_wood_chips(&mat, density, dust_mass, blade_pos);
            }
            let count = self.commit_solid(id, solid);
            if count >= 2 {
                self.mech.saw_cuts.remove(&id);
                for av in self.avatars() {
                    if let Some(i) = self.index(av)
                        && (self.world.bodies[i].structure.position[0] - blade_pos).length() < 8.0
                    {
                        self.note(av, format!("sawblade: cut into {count} pieces"));
                    }
                }
            }
        }
    }
}
