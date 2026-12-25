//! The contacts' places in the world, moved with the origin the search runs from
//! (`structure/local.rs`).

use super::super::friction::Carried;
use super::super::ground::{Ground, closest};
use super::{Contacts, Side};
use creeer_math::glam::DVec3;
use std::sync::Arc;

impl Contacts {
    /// Moves every place in the world they keep by `by`.
    pub(super) fn shifted(&mut self, by: DVec3) {
        for c in &mut self.list {
            for side in [&mut c.a, &mut c.b, &mut c.anchor] {
                if let Side::Fixed(p) = side {
                    *p += by;
                }
            }
        }
        for carried in self.carried.iter_mut().flatten().flatten() {
            if let Carried::Fixed(p) = carried {
                *p += by;
            }
        }
        for sampled in self.patches.iter_mut().filter_map(|p| p.sampled.as_mut()) {
            for (foot, _) in &mut Arc::make_mut(sampled).feet {
                *foot += by;
            }
        }
        self.joints.shifted(by);
        self.origin -= by;
        self.kept.clear();
    }

    /// The point of the ground closest to a point at `pa`, near `pb`, and the ground's normal
    /// there.
    pub(super) fn on_ground(&self, pa: DVec3, pb: DVec3) -> Option<(DVec3, DVec3)> {
        let ground: &dyn Ground = self.ground.as_deref()?;
        let (q, n) = closest(ground, pa + self.origin, pb + self.origin)?;
        Some((q - self.origin, n))
    }
}
