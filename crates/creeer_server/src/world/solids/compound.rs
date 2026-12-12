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
            return false;
        };
        body.structure.velocity[0] = vel + spin.cross(body.structure.position[0] - old_pos);
        body.structure.angular_velocity[0] = spin;
        body.sleep.asleep = asleep;
        self.world.bodies[idx] = body;
        self.solids.prev_motion.insert(
            root,
            (
                self.world.bodies[idx].structure.velocity[0],
                spin,
            ),
        );
        if let Some(&(pivot, _)) = self.trees.hinged_pivots.get(&root)
            && let Some(k) = (self.world.joints().iter())
                .position(|j| j.a.0 == idx && j.b.is_none())
        {
            self.world.joint_mut(k).at_a = pivot - centre;
        }
        self.changed.push(root);
        true
    }

}
