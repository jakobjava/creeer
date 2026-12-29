//! What hands bring to a vice and take out of it (`vice.rs`).

use super::*;

impl ServerWorld {
    /// What is held over the open jaws of `v` or between them, as it goes in, goes by the jaw and the
    /// screws until it is clear of them, as what is gripped does: hands slip it in and turn it there,
    /// and do not force it. (Turned on its way in it jammed between the jaw, which stands fast, and the
    /// bench's edge, with all the strength of two arms at the lever of its half width: the bench was
    /// thrown aside or broke, and the piece was flung over it. The user, 2026-12-29: "it entire table
    /// is wobbeling, i cant let go, evrything is vibrating".)
    pub(super) fn lets_in(&mut self, v: &Vice) {
        let Some(mouth) = self.node_pose(v.host).map(|h| h * v.mouth) else {
            return;
        };
        let (half, over) = (0.5 * v.measures.jaw.x, -BESIDE..v.measures.opens + BESIDE);
        let held: Vec<EntityId> = (self.carrying.values())
            .filter(|c| c.input.is_some())
            .map(|c| c.load)
            .collect();
        for id in held {
            let Some(at) = self.pose_of(id).map(|p| mouth.inverse() * p) else {
                continue;
            };
            let near = at.position.x.abs() < half && at.position.y.abs() < NEAR;
            if !near || !over.contains(&at.position.z) || self.flat_in(id, at).is_none() {
                continue;
            }
            for by in v.parts.iter().chain([&v.host.0]) {
                if let (Some(i), Some(j)) = (self.index(*by), self.index(id)) {
                    self.world.let_pass(i, j);
                    self.parting.insert((*by, id));
                }
            }
        }
    }
}
