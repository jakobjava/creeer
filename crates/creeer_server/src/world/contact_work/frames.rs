//! The matter of a body as its solids stand in the world now: what a contact that lasts (a disc
//! turning against it, ADR-0126) reads each tick, without a cast and without a copy.

use super::super::building_cut::part_chain;
use super::resolve::WorkFrame;
use super::*;

impl ServerWorld {
    /// Every solid of body `id` with its frame: a built member's part solids (each by its
    /// element nearest `near`, as a strike there resolves it), a compound's pieces, or the one
    /// solid (a loose piece's only once staged, `ensure_solid`).
    pub(in crate::world) fn matter_frames(
        &self,
        id: EntityId,
        near: DVec3,
    ) -> Vec<(&SolidBody, WorkFrame)> {
        let Some(i) = self.index(id) else {
            return Vec::new();
        };
        let s = &self.world.bodies[i].structure;
        if let Some(parts) = self.building.part_solids.get(&id) {
            return (parts.iter())
                .filter_map(|part| {
                    let (link, a, b, t) = part_chain(s, &part.elements)
                        .into_iter()
                        .filter_map(|link| {
                            let (a, b, _) = s.member(link.e)?;
                            let (pa, d) = (s.position[a], s.position[b] - s.position[a]);
                            let t = ((near - pa).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                            Some((link, pa, d, t))
                        })
                        .min_by(|x, y| {
                            let off = |(_, pa, d, t): &(_, DVec3, DVec3, f64)| {
                                (*pa + *d * *t - near).length_squared()
                            };
                            off(x).total_cmp(&off(y))
                        })?;
                    let axes = s.member_frame(link.e)?;
                    let axis = b.normalize_or(DVec3::Z);
                    let station = part.origin_z + link.s0 + t * (link.s1 - link.s0);
                    let origin = a + b * t - axis * station;
                    Some((
                        &part.solid,
                        WorkFrame::from_axes(origin, axes.y, axes.z, axis),
                    ))
                })
                .collect();
        }
        if self.is_compound(id) {
            return super::super::solids::compound_pieces(&self.solids, id)
                .into_iter()
                .filter_map(|(piece, ..)| {
                    let (at, turn) = self.piece_world_pose(piece)?;
                    let solid = self.solids.bodies.get(&piece)?;
                    Some((solid, WorkFrame::from_quat(at, turn)))
                })
                .collect();
        }
        let (solid, align) = match self.solids.bodies.get(&id) {
            Some(solid) => (solid, DQuat::IDENTITY),
            None => match self.solids.pending.get(&id) {
                Some((solid, align)) => (solid, *align),
                None => return Vec::new(),
            },
        };
        let turn = (s.orientation[0] * align).normalize();
        vec![(solid, WorkFrame::from_quat(s.position[0], turn))]
    }
}
