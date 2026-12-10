//! The powered circular saw (`MechKind::Saw`) cutting timber solids (G3.1, ADR-0049):
//! the blade's own disc and kerf applied as a planar cut, fed material only.

use super::*;
use creeer_math::glam::{DQuat, DVec3};
use creeer_sim::items::{Bulk, Item};
use creeer_sim::solid::{FaceSurface, PlaneExtent, SolidCut};

impl ServerWorld {
    /// Powered circular sawblade (`MechKind::Saw`) cutting. The blade is a disc of its own
    /// `radius` turning in its own plane with its own `kerf` (both blade data, mounted with
    /// the part): each tick the disc is applied as a planar kerf slab bounded to the disc, in
    /// the body's own frame. What has been cut stays cut in the solid's geometry, so progress
    /// is made only by feeding material through the blade — a blade left spinning against
    /// stationary wood removes nothing more, and a workpiece withdrawn keeps its groove.
    /// Sawdust is the kerf's removed volume at the solid's density, merged into the dust heap
    /// at the blade rather than laid as a new entity per tick. A felled part still carrying
    /// its crown is refused outright (branches are limbed or bucked first, as by hand), so
    /// promoting it can never delete branch mass.
    pub(super) fn advance_saw_cuts(&mut self, hits: &[creeer_sim::mech_world::SawHit]) {
        for hit in hits {
            let id = EntityId(hit.entity);
            let Some(saw_part) = self.mech.world.part(hit.saw_id) else {
                continue;
            };
            let creeer_sim::mech_world::MechKind::Saw {
                radius: blade_r,
                kerf,
            } = saw_part.kind
            else {
                continue;
            };
            let (blade_pos, blade_axis) = (
                saw_part.world_pos,
                saw_part.world_axis.normalize_or(DVec3::X),
            );
            if self.has_kept_branches(id) {
                continue;
            }
            // Take ownership of an existing solid instead of cloning it per hit; a first
            // promotion returns the clone `ensure_solid` itself keeps staged. The staged
            // frame alignment (`align`, audit C6/ADR-0052) joins the body orientation
            // for every world<->local transform below and is consumed by `commit_solid`.
            let owned = self.solids.bodies.remove(&id);
            let was_owned = owned.is_some();
            let (mut solid, align) = match owned {
                Some(s) => (s, DQuat::IDENTITY),
                None => match self.ensure_solid(id) {
                    Some(pair) => pair,
                    None => continue,
                },
            };
            let Some(idx) = self.index(id) else {
                if was_owned {
                    self.solids.bodies.insert(id, solid);
                }
                continue;
            };
            let s = &self.world.bodies[idx].structure;
            let (pos, turn) = (s.position[0], (s.orientation[0] * align).normalize());
            let inv = turn.conjugate();
            let plane_pt = inv * (blade_pos - pos);
            let plane_n = (inv * blade_axis).normalize_or(DVec3::X);
            // The disc must reach the body at all (`plane_slab` bounds the kerf to the disc's
            // box, so a miss here would remove nothing anyway — this only spares the clip).
            if let Some((lo, hi)) = solid.bounds() {
                let centre = (lo + hi) * 0.5;
                if (plane_pt - centre).length() > (hi - lo).length() * 0.5 + blade_r {
                    if was_owned {
                        self.solids.bodies.insert(id, solid);
                    }
                    continue;
                }
            }
            // The disc's box as an oriented patch (audit M1/ADR-0052): half-width the
            // blade radius on both in-plane axes, the square patch that bounded the
            // disc before oriented extents existed.
            let along = plane_n.any_orthonormal_vector();
            let saw_cut = SolidCut::Plane {
                point: plane_pt,
                normal: plane_n,
                kerf,
                extent: Some(PlaneExtent {
                    center: plane_pt,
                    along,
                    half_along: blade_r,
                    across: plane_n.cross(along),
                    half_across: blade_r,
                }),
                surface: FaceSurface::CutWood,
            };
            let res = solid.apply(saw_cut.clone());
            if !res.changed {
                if was_owned {
                    self.solids.bodies.insert(id, solid);
                }
                continue;
            }
            let dust_mass = res.removed_volume * solid.density;
            let mat = solid.material.clone();
            let density = solid.density;
            if dust_mass > 1e-4 {
                self.lay_sawdust(&mat, density, dust_mass, blade_pos);
            }
            let count = self.commit_solid(id, solid, Some(saw_cut));
            if count >= 2 {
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

    /// `mass` kg of sawdust of `material` at the blade `at`: merged into the laid dust heap of
    /// the same matter already lying there (as digging merges into its heap), or laid as a new
    /// heap beside the blade. Sawing a log through therefore leaves one pile, not one entity
    /// per tick.
    fn lay_sawdust(&mut self, material: &str, density: f64, mass: f64, at: DVec3) {
        let dust = Bulk {
            mass,
            composition: vec![(material.to_owned(), 1.0)],
            temperature: 288.15,
            specific_heat: 2700.0,
            grain: 0.03,
            bulk_density: 0.35 * density,
        };
        // The heap lies on the ground under the blade (`lay` puts it there), so it is the
        // ground point, not the blade height, the next heap must be near.
        let ground = self.ground_under(at);
        let heap = (self.items.laid.iter())
            .find(|(_, (item, centre, _))| {
                matches!(item, Item::Bulk(b)
                    if b.composition.len() == 1 && b.composition[0].0 == material)
                    && (*centre - ground).length_squared() < 0.09
            })
            .map(|(&id, _)| id);
        if let Some(id) = heap
            && let Some((Item::Bulk(lying), ..)) = self.items.laid.get_mut(&id)
        {
            lying.merge(&dust);
            self.items.laid_log.push(id);
            return;
        }
        let up = character::plumb(&self.world, at);
        self.lay(Item::Bulk(dust), at, DQuat::from_rotation_arc(DVec3::Z, up));
    }
}
