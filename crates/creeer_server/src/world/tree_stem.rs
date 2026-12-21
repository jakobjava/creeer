//! Stem-solid helpers for fastening through solids (GS-12): the sliced chord along the
//! fastener at the contact station, the stem piece as the member a fastener meets, and the
//! tie detection.

use super::*;
use crate::world::building::crossing::Bar;
use creeer_physics::structure::nails::MemberFrame;

/// How far back of the contact station the stem chord's entry cast starts (m), and how far it
/// may run: past any trunk's far side.
const CHORD_BACK: f64 = 10.0;
const CHORD_MAX: f64 = 20.0;
/// The least sliced chord a fastener may meet (m): below it there is no stem there.
const CHORD_MIN: f64 = 1e-6;

impl ServerWorld {
    /// How thick standing tree `root`'s stem piece is along `way` at the contact station
    /// `station` (m): the chord of the stem solid itself sliced along the fastener axis
    /// there (GS-12), read from its cells, never a fixed trunk thickness.
    pub(super) fn stem_thickness_along(
        &self,
        solid: &creeer_sim::solid::SolidBody,
        root: EntityId,
        station: DVec3,
        way: DVec3,
    ) -> Result<f64, String> {
        let Some((origin, turn)) = self.piece_world_pose(root) else {
            return Err("its stem piece is gone".into());
        };
        let inv = turn.conjugate();
        let w = way.normalize_or(DVec3::Z);
        let local_w = inv * w;
        let s = inv * (station - origin);
        let back = s - local_w * CHORD_BACK;
        let forth = s + local_w * CHORD_BACK;
        let Some(enter) = solid.raycast(back, local_w, CHORD_MAX) else {
            return Err("not beside its stem".into());
        };
        let Some(exit) = solid.raycast(forth, -local_w, CHORD_MAX) else {
            return Err("not beside its stem".into());
        };
        let along = (exit.point - enter.point).dot(local_w);
        if along <= CHORD_MIN {
            return Err("not beside its stem".into());
        }
        Ok(along)
    }
}

impl ServerWorld {
    /// The standing tree body `index`'s node `node` is fastened to, if its ground end is tied
    /// to that tree's rooted stem (GS-12): the tie a fastener's Fixed joint makes.
    pub(super) fn tied_tree(
        &self,
        index: usize,
        node: usize,
    ) -> Option<creeer_net::entity::EntityId> {
        for j in self.world.joints() {
            let side = if j.a == (index, node) {
                j.b
            } else if j.b == Some((index, node)) {
                Some(j.a)
            } else {
                continue;
            };
            let Some((bi, _)) = side else { continue };
            let root = self.ids[bi];
            if self.trees.rooted_anchors.contains_key(&root) {
                return Some(root);
            }
        }
        None
    }
}

impl ServerWorld {
    /// The stem piece solid `root` as the member a fastener meets it (GS-12): its own wood,
    /// its pith as its axis, round at the stem's own radius there.
    pub(super) fn stem_bar(
        &self,
        root: EntityId,
        solid: &creeer_sim::solid::SolidBody,
    ) -> Result<Bar, String> {
        let Some((origin, turn)) = self.piece_world_pose(root) else {
            return Err("its stem piece is gone".into());
        };
        let first = solid.pith.first().copied().unwrap_or(DVec3::ZERO);
        let last = solid.pith.last().copied().unwrap_or(DVec3::Z);
        let ends = (origin + turn * first, origin + turn * last);
        let axis = (ends.1 - ends.0).normalize_or(DVec3::Z);
        let y = axis.any_orthonormal_vector();
        let z = axis.cross(y).normalize_or(DVec3::Y);
        let r = |at: DVec3| -> f64 {
            solid
                .slice_section(at, DVec3::Z)
                .map_or(0.05, |sec| (sec.area / std::f64::consts::PI).sqrt())
        };
        let half = 0.5 * (r(first) + r(last));
        Ok(Bar {
            id: root,
            element: None,
            ends,
            frame: creeer_physics::structure::nails::MemberFrame {
                a: 0,
                b: 0,
                y,
                z,
                half: [half, half],
                round: true,
            },
            wood: solid.material.clone(),
            chord: None,
        })
    }
}
