//! Rooted compound bodies (GS-9): the clamped stem-only body a rooted tree
//! stands on, its span hulls, and its in-place stem replacement.

use super::*;
use creeer_sim::solid::SolidBody;

impl ServerWorld {
    /// Clamps rooted `root`'s body node (position + orientation fixed:
    /// `Support::Clamped`, the root bonds of ADR-0071 D1 enforced as solver
    /// support masks at the node — no joint group for a walking character to
    /// drag into its solve; measured ~16 ms/tick for a 42-tree stand stepping
    /// as awake Fixed-joint groups, GS-9 probe). At rest it goes straight to
    /// sleep under its present loads.
    pub(super) fn clamp_rooted_body(&mut self, root: EntityId) {
        let Some(idx) = self.index(root) else { return };
        let body = &mut self.world.bodies[idx];
        body.structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
        body.solver.reset_history(&body.structure);
        if body.structure.velocity[0].length_squared() < 1e-12
            && body.structure.angular_velocity[0].length_squared() < 1e-12
        {
            body.sleep_now();
        } else {
            body.wake();
        }
    }

    /// Frees rooted `root`'s body node again (its clamp followed a fragment).
    pub(super) fn unclamp_rooted_body(&mut self, root: EntityId) {
        let Some(idx) = self.index(root) else { return };
        let body = &mut self.world.bodies[idx];
        body.structure
            .set_support(0, creeer_physics::structure::Support::Free);
        body.solver.reset_history(&body.structure);
        body.wake();
    }

    /// Builds rooted `root`'s clamped body at its root pose (`origin`, `turn`
    /// place the root piece frame): exact compound mass/inertia/centre from
    /// the GS-6 registry sum, but hulls from the stem piece only. Branch
    /// pieces ride the registry (bonds, poses, severance) without hulls while
    /// rooted — 155 branch pieces × 2 hulls a tree measured ~25 ms/tick of
    /// detect against neighbours (2026-12-16 probe), for collision nobody can
    /// reach on a standing crown; the fall builds the full hull set
    /// (`body_for_compound`, GS-8) when branches can fall. Returns the body
    /// and the centre of mass in the root frame.
    pub(super) fn rooted_body(
        &mut self,
        root: EntityId,
        origin: DVec3,
        turn: creeer_math::glam::DQuat,
    ) -> Option<(super::Body, DVec3, (f64, DVec3, creeer_math::glam::DMat3))> {
        let pieces = super::solids::compound_pieces(&self.solids, root);
        let (mass, centre, inertia) = super::solids::compound_mass(&self.solids, root, &pieces)?;
        let stem = self.solids.bodies.get(&root)?.clone();
        let stem = &stem;
        // Stem hulls as contiguous spans of at most 3 ring cells (in build
        // order, root to tip): the least-bloat regrouping `physics_hulls`
        // does for a general solid measured ~17 ms fresh for one stem
        // (GS-9 probe) — a stem's neighbours are its least-bloat partners
        // anyway. Each span hulls from sampled ring points (first/middle/
        // last cell, every second vertex: a 10-gon decimation of the
        // 20-sided rings), because Quickhull over a span's full ring points
        // measured ~1.6 ms a span while sampled points cost ~0.4 ms.
        // Deviation: decimation flats at cos(π/10) ≈ 0.95 of the surface
        // radius (~5% of radius, inside the walk test's surface-radius
        // penetration bound) plus the span chord the mid ring bounds.
        // Span hulls are cached per stem revision in the piece-hulls cache
        // (cap sentinel `usize::MAX`, stored about the stem centroid): a
        // branch batch's restand then only translates cached hulls to the new
        // compound centre instead of re-running Quickhull per span.
        let (_, stem_cen, _) = stem.mass_properties();
        let cached = self
            .solids
            .piece_hulls
            .get(&root)
            .filter(|c| c.cap == usize::MAX && c.revision == stem.revision)
            .map(|c| c.hulls.clone());
        let hulls = match cached {
            Some(hulls) => hulls
                .into_iter()
                .map(|h| h.about(centre - stem_cen))
                .collect(),
            None => {
                let cells = stem.cells();
                // Spans of at most 3 ring cells: wider spans cone across the root
                // flare and stand centimetres proud of the drawn trunk there
                // (measured +4 cm at 1.5 m up a flared spruce, GS-9 probe), which
                // the walk-into and fasten-to checks read as the trunk's surface.
                let per = 3usize;
                let mut built = Vec::new();
                let mut about_centre = Vec::new();
                for span in cells.chunks(per) {
                    let mut chosen: Vec<&creeer_sim::solid::ConvexCell> =
                        vec![&span[0], &span[span.len() - 1]];
                    if span.len() > 2 {
                        chosen.push(&span[span.len() / 2]);
                    }
                    let pts: Vec<DVec3> = chosen
                        .iter()
                        .flat_map(|c| c.vertices.iter().step_by(2).copied())
                        .collect();
                    if let Ok((hull, cen)) = creeer_physics::world::hull::Hull::new(&pts) {
                        built.push(hull.clone().about(stem_cen - cen));
                        about_centre.push(hull.about(centre - cen));
                    }
                }
                let (smass, scen, sinertia) = stem.mass_properties();
                self.solids.piece_hulls.insert(
                    root,
                    super::solids::CachedPieceHulls {
                        revision: stem.revision,
                        pos: DVec3::ZERO,
                        turn: creeer_math::glam::DQuat::IDENTITY,
                        cap: usize::MAX,
                        mass: smass,
                        centroid: scen,
                        inertia: sinertia,
                        hulls: built,
                    },
                );
                about_centre
            }
        };
        if hulls.is_empty() {
            return None;
        }
        let mut iter = hulls.into_iter();
        let first = iter.next()?;
        let at = origin + turn * centre;
        let mut body = super::Body::rigid_with(
            creeer_physics::world::shape::Shape::Hull(std::sync::Arc::new(first)),
            mass,
            inertia,
            at,
            DT,
        );
        for hull in iter {
            body.shapes.push((
                0,
                creeer_physics::world::shape::Shape::Hull(std::sync::Arc::new(hull)),
            ));
        }
        body.structure.orientation[0] = turn;
        // The clamp itself (see `clamp_rooted_body`): node fixed in the solver.
        body.structure
            .set_support(0, creeer_physics::structure::Support::Clamped);
        if let Some(d) = self.items.densities.as_ref() {
            d.tag_solid(&mut body, stem);
        }
        body.solver.reset_history(&body.structure);
        Some((body, centre, (mass, centre, inertia)))
    }

    /// Re-stands rooted `root`'s clamped body from its current pieces on the
    /// pose/motion in `snap` (the `rebuild_compound_body` contract, stem
    /// hulls only): the anchor joint follows the new centre.
    pub(super) fn restand_rooted_body(
        &mut self,
        root: EntityId,
        snap: (DVec3, creeer_math::glam::DQuat, DVec3, DVec3, DVec3),
    ) -> bool {
        let (root_origin, root_turn, old_pos, vel, spin) = snap;
        let Some(idx) = self.index(root) else {
            return false;
        };
        let asleep = self.world.bodies[idx].sleep.asleep;
        let Some((mut body, _centre, meas)) = self.rooted_body(root, root_origin, root_turn) else {
            self.solids.compound_cache.remove(&root);
            return false;
        };
        body.structure.velocity[0] = vel + spin.cross(body.structure.position[0] - old_pos);
        body.structure.angular_velocity[0] = spin;
        body.sleep.asleep = asleep;
        self.world.replace(idx, body);
        // A replaced body loses its sleep-load record with its solver
        // history: re-sleep properly under present loads (or wake cleanly).
        if asleep {
            let b = &mut self.world.bodies[idx];
            if b.structure.velocity[0].length_squared() < 1e-12
                && b.structure.angular_velocity[0].length_squared() < 1e-12
            {
                b.sleep_now();
            } else {
                b.wake();
            }
        }
        self.solids
            .prev_motion
            .insert(root, (self.world.bodies[idx].structure.velocity[0], spin));
        self.changed.push(root);
        self.mark_compound_dirty(root);
        self.refresh_compound_cache_measured(root, Some(meas));
        true
    }

    /// Replaces rooted `root`'s stem piece with `solid` (same frame: the
    /// strike path's in-place commit) and re-stands its clamped body on the
    /// pose it had, so the stem frame — centreline coordinates — never shifts
    /// under blows landed on it.
    pub(super) fn replace_stem_piece(&mut self, root: EntityId, solid: SolidBody) -> bool {
        let Some(snap) = self.compound_snapshot(root) else {
            return false;
        };
        self.solids.bodies.insert(root, solid);
        self.restand_rooted_body(root, snap)
    }

    /// Encoded spec bytes of rooted compound `root` (stem + branch pieces):
    /// the materialisation payload one tree costs (bounded in tests).
    #[cfg(test)]
    pub(super) fn rooted_spec_bytes(&self, root: EntityId) -> usize {
        super::solids::compound_pieces(&self.solids, root)
            .iter()
            .filter_map(|(pid, _, _)| self.solids.bodies.get(pid))
            .map(super::solids::encode_solid)
            .map(|b| b.len())
            .sum()
    }

    /// A hash of rooted compound `root`'s specs and piece poses: an untouched
    /// tree dematerialised and re-materialised hashes equal (its recipe
    /// regrows the same matter).
    #[cfg(test)]
    pub(super) fn rooted_spec_hash(&self, root: EntityId) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x0100_0193);
        };
        // Entity ids are deliberately not hashed: a re-materialisation hands
        // out fresh ones for the same matter.
        for (k, (pid, pos, turn)) in super::solids::compound_pieces(&self.solids, root)
            .iter()
            .enumerate()
        {
            mix(k as u64);
            if let Some(solid) = self.solids.bodies.get(pid) {
                for b in super::solids::encode_solid(solid) {
                    mix(u64::from(b));
                }
            }
            for v in [pos.x, pos.y, pos.z, turn.x, turn.y, turn.z, turn.w] {
                mix(v.to_bits());
            }
        }
        for b in self.solids.bonds.iter().filter(|b| b.stem == root) {
            mix(b.break_stress.to_bits());
            for v in [
                b.foliage_kg,
                b.stem_local.x,
                b.stem_local.y,
                b.stem_local.z,
                b.branch_local.x,
                b.branch_local.y,
                b.branch_local.z,
                b.base_radius,
            ] {
                mix(v.to_bits());
            }
        }
        h
    }
}
