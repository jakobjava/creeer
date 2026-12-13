//! Compound bodies (a felled crown is one rigid body of several solids):
//! piece poses, world poses, and rebuilding a compound's body in place from
//! its pieces while keeping the rigid motion it had.

use super::build::{body_for_compound, compound_mass, compound_pieces};
use super::*;

impl ServerWorld {
    /// The compound root (stem piece) `pid` rides in, or `pid` itself when it
    /// is a root (every single solid is its own compound of one).
    pub(crate) fn compound_root_of(&self, pid: EntityId) -> EntityId {
        self.solids
            .piece_pose
            .get(&pid)
            .map_or(pid, |(root, _, _)| *root)
    }

    /// Whether `root` carries bonded pieces (a multi-piece compound). A
    /// compound whose bonds have all severed is an ordinary single solid and
    /// takes the single commit path again.
    pub(in crate::world) fn is_compound(&self, root: EntityId) -> bool {
        self.solids.bonds.iter().any(|b| b.stem == root)
    }

    /// Compound `root`'s root piece world pose (origin (m), turn): its body
    /// node sits at the compound centre of mass, so the root origin is the
    /// node pulled back by the centre in root coords.
    pub(in crate::world) fn root_world_pose(&self, root: EntityId) -> Option<(DVec3, DQuat)> {
        let idx = self.index(root)?;
        let s = &self.world.bodies[idx].structure;
        let (pos, turn) = (s.position[0], s.orientation[0]);
        let pieces = compound_pieces(&self.solids, root);
        let (_, centre, _) = compound_mass(&self.solids, root, &pieces)?;
        Some((pos - turn * centre, turn))
    }

    /// Piece `pid`'s world pose (origin (m), turn from its solid-local frame):
    /// its root's composed with its pose in the root frame. The one pose every
    /// caller (aim, commits, drawing, tests) reads a piece by.
    pub(crate) fn piece_world_pose(&self, pid: EntityId) -> Option<(DVec3, DQuat)> {
        let root = self.compound_root_of(pid);
        let (origin, turn) = self.root_world_pose(root)?;
        match self.solids.piece_pose.get(&pid) {
            None => Some((origin, turn)),
            Some((_, pos, rel)) => Some((origin + turn * *pos, (turn * *rel).normalize())),
        }
    }

    /// Captures compound `root`'s root-piece world pose and its body's rigid
    /// motion (node position, velocity, spin), before its pieces are mutated:
    /// the rebuild after the mutation re-stands the body on this pose.
    pub(in crate::world) fn compound_snapshot(
        &self,
        root: EntityId,
    ) -> Option<(DVec3, DQuat, DVec3, DVec3, DVec3)> {
        let idx = self.index(root)?;
        let s = &self.world.bodies[idx].structure;
        let (origin, turn) = self.root_world_pose(root)?;
        Some((
            origin,
            turn,
            s.position[0],
            s.velocity[0],
            s.angular_velocity[0],
        ))
    }

    /// Hinge wood strength of `solid` at `pivot_local` (its frame): the
    /// remaining section's area and its elastic section modulus about the
    /// hinge axis (`across_local`, in the section plane), with the material
    /// law's bending strength along the grain — the same law data the node
    /// bonds break at. `None` where no section or no law: such a hinge is
    /// held only by the angle bound in `release_hinges`, never invented.
    /// (Re)builds compound `root`'s severance cache from its pieces as they
    /// stand: total mass and centre exactly as `compound_mass` sums them,
    /// per-piece mass (with bonded foliage), centre and AABB in the root
    /// frame, fingerprinted by each piece's solid revision. Called when the
    /// compound's body is built; the severance tick re-checks freshness and
    /// refreshes on any revision move (a cut) or split. A compound too light
    /// for a body loses its cache.
    pub(in crate::world) fn refresh_compound_cache(&mut self, root: EntityId) {
        let pieces = compound_pieces(&self.solids, root);
        let Some((total, centre, _)) = compound_mass(&self.solids, root, &pieces) else {
            self.solids.compound_cache.remove(&root);
            return;
        };
        // Sister support: a piece whose cells sit just below another piece's
        // cells (in the body's current up direction) rides on its sisters —
        // its bond does not carry its weight. Measured here, at refresh,
        // when the body's pose is the one being rebuilt for.
        let up_root = self.index(root).map_or(DVec3::Z, |idx| {
            let s = &self.world.bodies[idx].structure;
            s.orientation[0].conjugate() * s.position[0].normalize()
        });
        let mut cell_points: Vec<Vec<DVec3>> = Vec::with_capacity(pieces.len());
        let mut cached: Vec<(EntityId, u32, f64, DVec3, DVec3, DVec3, bool)> =
            Vec::with_capacity(pieces.len());
        for (pid, pos, turn) in &pieces {
            let Some(solid) = self.solids.bodies.get(pid) else {
                self.solids.compound_cache.remove(&root);
                return;
            };
            let (wood, cen, _) = solid.mass_properties();
            let foliage = if *pid == root {
                0.0
            } else {
                self.solids
                    .bonds
                    .iter()
                    .find(|b| b.branch == *pid)
                    .map_or(0.0, |b| b.foliage_kg)
            };
            let centre_i = *pos + *turn * cen;
            let (lo, hi) = match solid.bounds() {
                Some((blo, bhi)) => {
                    let mut lo = DVec3::splat(f64::INFINITY);
                    let mut hi = DVec3::splat(f64::NEG_INFINITY);
                    for x in [blo.x, bhi.x] {
                        for y in [blo.y, bhi.y] {
                            for z in [blo.z, bhi.z] {
                                let p = *pos + *turn * DVec3::new(x, y, z);
                                lo = lo.min(p);
                                hi = hi.max(p);
                            }
                        }
                    }
                    (lo, hi)
                }
                None => (centre_i, centre_i),
            };
            cell_points.push(
                solid
                    .cells()
                    .iter()
                    .map(|c| *pos + *turn * c.centroid)
                    .collect(),
            );
            cached.push((
                *pid,
                solid.revision,
                wood + foliage,
                centre_i,
                lo,
                hi,
                false,
            ));
        }
        for (bi, entry) in cached.iter_mut().enumerate().skip(1) {
            let com_b = entry.3;
            entry.6 = cell_points.iter().enumerate().any(|(oi, pts)| {
                oi != bi
                    && pts.iter().any(|q| {
                        let rel = *q - com_b;
                        let along = rel.dot(up_root);
                        (-0.4..=-0.03).contains(&along) && (rel - up_root * along).length() < 0.4
                    })
            });
        }
        self.solids.compound_cache.insert(
            root,
            CompoundCache {
                total_mass: total,
                centre_root: centre,
                pieces: cached,
                up_root,
            },
        );
    }

    /// Whether compound `root`'s cache still matches its pieces (same solid
    /// ids, same revisions): a cut to any piece bumps its revision and this
    /// goes false until the next refresh.
    pub(in crate::world) fn compound_cache_fresh(&self, root: EntityId) -> bool {
        let Some(cache) = self.solids.compound_cache.get(&root) else {
            return false;
        };
        // Support flags were measured in the body's then-up direction: a
        // body turned ~20° since (falling, landing) needs them re-measured.
        if let Some(idx) = self.index(root) {
            let s = &self.world.bodies[idx].structure;
            let up_now = s.orientation[0].conjugate() * s.position[0].normalize();
            if up_now.dot(cache.up_root) < 0.94 {
                return false;
            }
        }
        let pieces = compound_pieces(&self.solids, root);
        pieces.len() == cache.pieces.len()
            && pieces
                .iter()
                .zip(&cache.pieces)
                .all(|((pid, _, _), (cid, rev, _, _, _, _, _))| {
                    *pid == *cid
                        && self
                            .solids
                            .bodies
                            .get(pid)
                            .is_some_and(|s| s.revision == *rev)
                })
    }

    /// Rebuilds compound `root`'s body in place from its pieces as they now
    /// stand in the registry, on the root pose in `snap` (taken before the
    /// mutation), carrying the rigid motion in `snap` to the new centre of
    /// mass: velocities are the old rigid field at the new node, spin the old
    /// spin — mass and momentum of the wood are conserved exactly. The hinge
    /// anchor follows the new centre, the severance tick's previous motion is
    /// reset to the rebuilt state (no false acceleration spike), and the
    /// entity is marked changed (its kind carries new piece shapes/poses).
    /// False when there is no body to rebuild or the compound is now too
    /// light for one (the caller lays the difference and cleans up).
    pub(in crate::world) fn rebuild_compound_body(
        &mut self,
        root: EntityId,
        snap: (DVec3, DQuat, DVec3, DVec3, DVec3),
    ) -> bool {
        let (root_origin, root_turn, old_pos, vel, spin) = snap;
        let Some(idx) = self.index(root) else {
            return false;
        };
        let asleep = self.world.bodies[idx].sleep.asleep;
        let Some((mut body, centre)) = body_for_compound(
            &self.solids,
            root,
            root_origin,
            root_turn,
            self.items.densities.as_ref(),
        ) else {
            self.solids.compound_cache.remove(&root);
            return false;
        };
        body.structure.velocity[0] = vel + spin.cross(body.structure.position[0] - old_pos);
        body.structure.angular_velocity[0] = spin;
        body.sleep.asleep = asleep;
        // Replace via `World::replace` so planet gravity, rest-frame shift, and
        // solver history are all bound to the world and the carried velocity
        // (direct slot assignment dropped planet gravity back to uniform -Y and
        // left stale history, kicking rebuilt compounds sideways across the terrain).
        self.world.replace(idx, body);
        self.solids
            .prev_motion
            .insert(root, (self.world.bodies[idx].structure.velocity[0], spin));
        if let Some(&(pivot, _)) = self.trees.hinged_pivots.get(&root)
            && let Some(k) =
                (self.world.joints().iter()).position(|j| j.a.0 == idx && j.b.is_none())
        {
            self.world.joint_mut(k).at_a = pivot - centre;
        }
        self.changed.push(root);
        self.refresh_compound_cache(root);
        true
    }
}
