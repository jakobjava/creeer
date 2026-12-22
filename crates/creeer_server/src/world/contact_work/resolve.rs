//! Resolving the struck solid for the one strike handler (GS-5): which
//! stored record the aimed entity has -- a built FEA member's part solid,
//! a compound's struck piece, a plain solid, or a loose piece staged for
//! promotion -- plus the frame (origin m, axes) that maps the solid's
//! local frame (m, grain its +Z) to the world, and the cast's hit in it.
//! Dispatch is by registry membership only (`building.built` +
//! `building.part_solids`, then the solids/items registries); an anchored
//! built structure resolves its part solid here without ever asking
//! `ensure_solid` about promotion (that case split is GS-11's to delete
//! with born-solid completion; the handler simply stops asking it).

use super::super::building_cut::{Link, part_chain};
use super::*;
use creeer_math::glam::DMat3;

/// A struck solid's local-to-world frame: origin (m, world) and the
/// local axes as world columns. World-to-local is the transpose product
/// (component dots), which is the inverse for the orthonormal frames of
/// plain/compound solids and exactly the built member frame's own dot
/// conversions (its section axes need not stand square to the chord).
#[derive(Clone, Copy, Debug)]
pub(in crate::world) struct WorkFrame {
    pub(in crate::world) pos: DVec3,
    mat: DMat3,
}

impl WorkFrame {
    /// A solid's frame from its world pose (origin m, turn).
    pub(in crate::world) fn from_quat(pos: DVec3, turn: DQuat) -> Self {
        Self {
            pos,
            mat: DMat3::from_quat(turn),
        }
    }

    /// A built part's frame from its member basis (section y, section z,
    /// chord axis; see `building_part_solid.rs` for the local axes).
    pub(in crate::world) fn from_axes(pos: DVec3, x: DVec3, y: DVec3, z: DVec3) -> Self {
        Self {
            pos,
            mat: DMat3::from_cols(x, y, z),
        }
    }

    /// Origin and turn of this frame (a mark contact's pose: a plain
    /// solid's own pose, a built part's basis as a turn).
    pub(in crate::world) fn pose(&self) -> (DVec3, DQuat) {
        (self.pos, DQuat::from_mat3(&self.mat))
    }

    /// A world direction in local components (dimensionless).
    pub(in crate::world) fn local_dir(&self, w: DVec3) -> DVec3 {
        self.mat.transpose() * w
    }

    /// A world point in local coordinates (m).
    pub(in crate::world) fn local_point(&self, w: DVec3) -> DVec3 {
        self.mat.transpose() * (w - self.pos)
    }

    /// A local point in world coordinates (m).
    pub(in crate::world) fn world_point(&self, l: DVec3) -> DVec3 {
        self.pos + self.mat * l
    }

    /// A local direction in world components (dimensionless).
    pub(in crate::world) fn world_dir(&self, l: DVec3) -> DVec3 {
        self.mat * l
    }
}

/// The solid a contact was resolved onto, with its frame, cast hit and
/// drive in local components, and the body's rigid motion at the frame
/// origin (m/s, rad/s; a split-off flake inherits it there, LAWS 3).
pub(super) enum Struck {
    /// A plain solid, a compound piece (`piece_id` its solid id), or a
    /// loose piece whose promotion the commit will make real (C6).
    Solid {
        piece_id: EntityId,
        solid: SolidBody,
        frame: WorkFrame,
        hit: SolidHit,
        aim_local: DVec3,
        vel: DVec3,
        spin: DVec3,
    },
    /// A built FEA member's part solid: the structure `id`, its part
    /// index and struck element, and its element chain for the
    /// post-commit re-slice hook.
    Built {
        id: EntityId,
        part: usize,
        element: usize,
        chain: Vec<Link>,
        solid: SolidBody,
        frame: WorkFrame,
        hit: SolidHit,
        aim_local: DVec3,
        vel: DVec3,
        spin: DVec3,
    },
}

/// A resolution: the struck solid, or a built member whose drive has no
/// local direction at all (its handler pass refuses cleanly, removing
/// nothing, as the built strike always did).
pub(super) enum Resolved {
    Struck(Box<Struck>),
    ZeroAim,
}

impl ServerWorld {
    /// The struck solid of entity `id` under `ray` (GS-5 dispatch):
    /// built part solid first (registry membership), then compound
    /// pieces, then the plain/promotable solid. `None` where the entity
    /// carries no workable solid or the cast presents nothing.
    pub(super) fn resolve_struck(
        &mut self,
        id: EntityId,
        at: DVec3,
        way: DVec3,
        ray: &WorkRay,
    ) -> Option<Resolved> {
        self.resolve_inner(id, at, way, ray, false)
    }

    /// A streamed drag aim's resolution (ADR-00XX): the strike
    /// resolution above plus the outward fallback of [`cast_past`]
    /// between the aim casts — judged exactly as a strike's blow,
    /// with the built member's square fallback included for every
    /// solid. The handler's own past casts keep their two aim casts
    /// (measured round 10: outward there severs a wedge groove it
    /// should only trench, `drag_tests2`); the fallback belongs to
    /// where the hand aims, not to where the sized cut lands.
    pub(super) fn resolve_aim(&mut self, id: EntityId, at: DVec3, way: DVec3) -> Option<Resolved> {
        self.resolve_inner(id, at, way, &WorkRay::Past, true)
    }

    fn resolve_inner(
        &mut self,
        id: EntityId,
        at: DVec3,
        way: DVec3,
        ray: &WorkRay,
        outward: bool,
    ) -> Option<Resolved> {
        if self.building.built.contains_key(&id) && self.building.part_solids.contains_key(&id) {
            return self.resolve_built(id, at, way, ray);
        }
        // Workable matter (already a SolidBody -- a felled stem or branch
        // included -- or a loose solid piece): any material. Containers
        // (hollow pieces) stay unworked.
        let workable = self.solids.bodies.contains_key(&id)
            || self.items.bodies.get(&id).is_some_and(
                |item| matches!(item, Item::Piece(p, inside) if inside.is_empty() && p.wall == 0.0),
            );
        if !workable {
            return None;
        }
        if self.is_compound(id) {
            return self.resolve_compound(id, at, way, ray, outward);
        }
        // Staged promotion (C6): transform with the effective orientation
        // (`body * align`); nothing persists unless a changed cut commits.
        let (sol, align) = self.ensure_solid(id)?;
        let idx = self.index(id)?;
        let s = &self.world.bodies[idx].structure;
        let frame = WorkFrame::from_quat(s.position[0], (s.orientation[0] * align).normalize());
        let (hit, aim_local) = cast_hit(&sol, &frame, at, way, ray, outward)?;
        let (vel, spin) = self.motion_at(id, frame.pos);
        Some(Resolved::Struck(Box::new(Struck::Solid {
            piece_id: id,
            solid: sol,
            frame,
            hit,
            aim_local,
            vel,
            spin,
        })))
    }

    /// A compound root's struck piece: whichever piece's cast lands
    /// closest to the anchor (`at`, or the disc centre for a disc ray).
    fn resolve_compound(
        &mut self,
        id: EntityId,
        at: DVec3,
        way: DVec3,
        ray: &WorkRay,
        outward: bool,
    ) -> Option<Resolved> {
        let anchor = match ray {
            WorkRay::Past => at,
            WorkRay::Disc { centre, .. } => *centre,
        };
        let mut best: Option<(f64, Struck)> = None;
        for (pid, _, _) in super::super::solids::compound_pieces(&self.solids, id) {
            let (Some(sol), Some((ppos, pturn))) = (
                self.solids.bodies.get(&pid).cloned(),
                self.piece_world_pose(pid),
            ) else {
                continue;
            };
            let frame = WorkFrame::from_quat(ppos, pturn);
            let Some((hit, aim_local)) = cast_hit(&sol, &frame, at, way, ray, outward) else {
                continue;
            };
            let score = (frame.world_point(hit.point) - anchor).length();
            if best.as_ref().is_none_or(|(s, _)| score < *s) {
                let (vel, spin) = self.motion_at(id, frame.pos);
                best = Some((
                    score,
                    Struck::Solid {
                        piece_id: pid,
                        solid: sol,
                        frame,
                        hit,
                        aim_local,
                        vel,
                        spin,
                    },
                ));
            }
        }
        best.map(|(_, s)| Resolved::Struck(Box::new(s)))
    }

    /// A built member's part solid: the member nearest the aimed point
    /// (its station the point's own projection, clamped) in its local
    /// part frame (grain +Z from the part's birth start). A past cast
    /// whose drive runs obliquely along the member can graze past the
    /// remaining surface (the aimed point stands where wood has since
    /// been cut away): then cast squarely in from outside at that
    /// station, between the 0.45 m and 0.8 m casts.
    fn resolve_built(
        &mut self,
        id: EntityId,
        at: DVec3,
        way: DVec3,
        ray: &WorkRay,
    ) -> Option<Resolved> {
        let i = self.index(id)?;
        let (e, t) = {
            let s = &self.world.bodies[i].structure;
            (0..s.element_count())
                .filter_map(|e| s.member(e).map(|(a, b, _)| (e, a, b)))
                .map(|(e, a, b)| {
                    let (pa, pb) = (s.position[a], s.position[b]);
                    let d = pb - pa;
                    let t_raw = (at - pa).dot(d) / d.length_squared();
                    let t = t_raw.clamp(0.05, 0.95);
                    (e, t_raw.clamp(0.0, 1.0), (pa + d * t - at).length())
                })
                .min_by(|x, y| x.2.total_cmp(&y.2))
                .map(|(e, t, _)| (e, t))?
        };
        let p = self
            .building
            .part_solids
            .get(&id)?
            .iter()
            .position(|part| part.elements.contains(&e))?;
        let elements = self.building.part_solids[&id][p].elements.clone();
        let origin_z = self.building.part_solids[&id][p].origin_z;
        let (chain, frame_m, pa, pb) = {
            let s = &self.world.bodies[i].structure;
            let frame = s.member_frame(e)?;
            let (a, b, _) = s.member(e)?;
            (
                part_chain(s, &elements),
                frame,
                s.position[a],
                s.position[b],
            )
        };
        let link = chain.iter().find(|l| l.e == e)?;
        let (y_frame, z_frame) = (frame_m.y, frame_m.z);
        let axis_cur = (pb - pa).normalize_or(DVec3::Z);
        let s_hit = link.s0 + t * (link.s1 - link.s0);
        let on_axis = pa + (pb - pa) * t;
        let at_local = DVec3::new(
            (at - on_axis).dot(y_frame),
            (at - on_axis).dot(z_frame),
            origin_z + s_hit,
        );
        let solid = self.building.part_solids[&id][p].solid.clone();
        // The local origin's world point: `on_axis` stands at local
        // station `origin_z + s_hit` on the axis.
        let pos = on_axis - axis_cur * (origin_z + s_hit);
        let frame = WorkFrame::from_axes(pos, y_frame, z_frame, axis_cur);
        let (hit, aim_local) = match ray {
            WorkRay::Past => {
                let aim_local = frame.local_dir(way).normalize_or_zero();
                if aim_local == DVec3::ZERO {
                    return Some(Resolved::ZeroAim);
                }
                let hit = cast_past(&solid, at_local, aim_local)?;
                (hit, aim_local)
            }
            WorkRay::Disc { .. } => cast_hit(&solid, &frame, at, way, ray, true)?,
        };
        let (vel, spin) = self.motion_at(id, frame.pos);
        Some(Resolved::Struck(Box::new(Struck::Built {
            id,
            part: p,
            element: e,
            chain,
            solid,
            frame,
            hit,
            aim_local,
            vel,
            spin,
        })))
    }

    /// Body `id`'s rigid motion at world point `pos` (m/s, rad/s): its
    /// node velocity carried by its spin to that point.
    fn motion_at(&self, id: EntityId, pos: DVec3) -> (DVec3, DVec3) {
        match self.index(id) {
            Some(idx) => {
                let s = &self.world.bodies[idx].structure;
                let spin = s.angular_velocity[0];
                (s.velocity[0] + spin.cross(pos - s.position[0]), spin)
            }
            None => (DVec3::ZERO, DVec3::ZERO),
        }
    }
}

/// The past cast with the outward fallback, in the solid's local
/// frame (m): in from behind the aimed point along the drive
/// (0.45 m behind, 1.5 m reach), falling back to squarely in from
/// outside at that station — radially from the grain axis (+Z local)
/// through the aimed point's own flank (0.45 m out, 1.5 m reach) —
/// then from further behind (0.8 m, 2.5 m reach). A drive running
/// obliquely along the work can graze past the remaining surface
/// (the aimed point stands where matter has since been cut away);
/// the outward cast meets it squarely. The built handler and a
/// drag's streamed aim (`resolve_aim`, ADR-00XX) use this full
/// sequence; the plain handler's past cast is its two aim casts
/// (see [`ServerWorld::resolve_aim`]).
fn cast_past(solid: &SolidBody, at_local: DVec3, aim_local: DVec3) -> Option<SolidHit> {
    let outward = DVec3::new(at_local.x, at_local.y, 0.0).normalize_or(DVec3::Y);
    solid
        .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
        .or_else(|| solid.raycast(at_local + outward * 0.45, -outward, 1.5))
        .or_else(|| solid.raycast(at_local - aim_local * 0.8, aim_local, 2.5))
}

/// The cast of `ray` onto `solid` in `frame`, with the drive in local
/// components: the past cast — [`cast_past`] with its outward
/// fallback when `outward` (a drag aim), else its two aim casts (the
/// handler) — or along the feed through the disc centre, gated to
/// hits inside the disc radius (m) of the centre.
fn cast_hit(
    solid: &SolidBody,
    frame: &WorkFrame,
    at: DVec3,
    way: DVec3,
    ray: &WorkRay,
    outward: bool,
) -> Option<(SolidHit, DVec3)> {
    match ray {
        WorkRay::Past => {
            let aim_local = frame.local_dir(way).normalize_or(DVec3::NEG_Z);
            let at_local = frame.local_point(at);
            let hit = if outward {
                cast_past(solid, at_local, aim_local)?
            } else {
                solid
                    .raycast(at_local - aim_local * 0.45, aim_local, 1.5)
                    .or_else(|| solid.raycast(at_local - aim_local * 0.8, aim_local, 2.5))?
            };
            Some((hit, aim_local))
        }
        WorkRay::Disc { centre, radius, .. } => {
            let centre_l = frame.local_point(*centre);
            let into_l = frame.local_dir(way).normalize_or_zero();
            if into_l == DVec3::ZERO {
                return None;
            }
            let diag = solid
                .bounds()
                .map_or(*radius, |(lo, hi)| (hi - lo).length());
            let reach = radius + diag;
            // The feed line meets the workpiece outside the disc, before
            // and past its centre: the rim never reaches it this pass.
            let reached = |hit: &SolidHit| (hit.point - centre_l).length() <= radius + 1e-9;
            let hit = (solid.raycast(centre_l - into_l * reach, into_l, 2.0 * reach))
                .filter(reached)
                .or_else(|| solid.raycast(centre_l, into_l, 2.0 * reach))
                .filter(reached)?;
            Some((hit, into_l))
        }
    }
}
