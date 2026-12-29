//! The joints', struts' and grips' places in the world, moved with the origin the search runs from
//! (`structure/local.rs`).

use super::group::Joints;
use creeer_math::glam::DVec3;

impl Joints {
    /// Moves every place in the world they keep by `by`.
    pub(crate) fn shifted(&mut self, by: DVec3) {
        for (_, joint) in self.list.iter_mut().filter(|(_, j)| j.b.is_none()) {
            joint.at_b += by;
        }
        for g in self.struts.iter_mut().filter(|g| g.strut.b.is_none()) {
            g.strut.at_b += by;
        }
        for g in &mut self.grips {
            g.shifted(by);
        }
    }
}
