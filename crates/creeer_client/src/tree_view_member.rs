//! The standing stem a point is on, as a struck member (its wood, the stem about the
//! point, its radius there): so a blow on a standing tree sounds on wood at the real
//! contact, never on the ground it stands in.

use super::TreeView;
use creeer_math::glam::DVec3;
use creeer_net::message::StruckMember;
use creeer_sim::trees::Tree;

impl TreeView {
    /// The member `point` (m, world) is on: the nearest standing stem within its radius
    /// (plus a hand's breadth), in that stem's leaned frame as the server strikes it.
    pub fn member_at(&self, point: DVec3) -> Option<StruckMember> {
        let mut best: Option<(f64, StruckMember)> = None;
        for t in self.cells.values().flatten() {
            if (t.base - point).length() > 40.0 {
                continue;
            }
            let species = &self.forest.species[usize::from(t.species)];
            // The grown stem she stands at (cached near the camera), else grown now for
            // this one point: its bowed centreline and surface radius, as struck.
            let grown_now;
            let grown: &Tree = match self.grown.get(&t.id) {
                Some(g) => g,
                None => {
                    grown_now = self.forest.grow(t);
                    &grown_now
                }
            };
            let leaned = creeer_sim::trees::spine::leaned_stem_turn(
                t.turn,
                t.seed,
                species.form.trunk_curve,
            );
            let local = leaned.conjugate() * (point - t.base);
            if !(0.0..=grown.height).contains(&local.z) {
                continue;
            }
            let radius = grown.surface_radius(local.z);
            let off = (local - grown.centreline_at(local.z))
                .reject_from(DVec3::Z)
                .length();
            if off > radius + 0.35 {
                continue;
            }
            let member = StruckMember {
                material: species.wood.clone(),
                a: t.base + leaned * grown.centreline_at((local.z - 0.8).max(0.0)),
                b: t.base + leaned * grown.centreline_at(local.z + 0.8),
                radius,
            };
            if best.as_ref().is_none_or(|(d, _)| off < *d) {
                best = Some((off, member));
            }
        }
        best.map(|(_, m)| m)
    }

    /// Hangs one piece's foliage clusters at its composed pose (entity pose
    /// with the piece's local pose), in its tree's leaf material.
    #[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
    pub(super) fn emit_piece_foliage(
        &self,
        out: &mut crate::physics_sandbox::PhysicsSnapshot,
        entity: creeer_net::entity::EntityId,
        piece_id: u32,
        spec: &[u8],
        seed: Option<u64>,
        pose: creeer_net::interp::Pose,
        local_pos: DVec3,
        local_turn: creeer_math::glam::DQuat,
        eye: DVec3,
    ) {
        let Some(seed) = seed else {
            return;
        };
        let Some(solid) = self.branch_solid(entity, piece_id, spec) else {
            return;
        };
        let Some(species_idx) = self
            .forest
            .species
            .iter()
            .position(|s| s.wood == solid.material)
        else {
            return;
        };
        let species = &self.forest.species[species_idx];
        let mass = if species.crown.outline == creeer_sim::trees::species::Outline::Cone {
            crate::tree_draw::Mass::Tier
        } else {
            crate::tree_draw::Mass::Clump
        };
        crate::solid_foliage::emit_branch_foliage(
            out,
            pose.position + pose.orientation * local_pos,
            pose.orientation * local_turn,
            &solid.pith,
            seed,
            u16::try_from(species_idx).unwrap_or(u16::MAX),
            species.form.color_variation.clamp(0.0, 0.35) as f32,
            mass,
            eye,
        );
    }

    /// The decoded branch solid for `(entity, piece)` at `spec`, decoded once
    /// per spec bytes (the foliage loop runs every frame).
    fn branch_solid(
        &self,
        entity: creeer_net::entity::EntityId,
        piece_id: u32,
        spec: &[u8],
    ) -> Option<std::sync::Arc<creeer_sim::solid::SolidBody>> {
        let mut cache = self.branch_solids.borrow_mut();
        let key = (entity.0, piece_id);
        if let Some((bytes, body)) = cache.get(&key)
            && bytes.as_slice() == spec
        {
            return body.clone();
        }
        let body = crate::solid_view::decode_solid(spec).map(std::sync::Arc::new);
        cache.insert(key, (spec.to_vec(), body.clone()));
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_sim::trees::Tree;

    #[test]
    fn a_point_on_a_standing_stem_names_its_wood_and_radius() {
        let data = crate::content::data();
        let terrain =
            creeer_server::world::load_terrain(&data, crate::planet_net::PLANET).expect("terrain");
        let mut view = TreeView::new(&terrain).expect("trees");
        let spawn = creeer_server::world::spawn_point(&terrain);
        view.update(&terrain, spawn, (0, 0));
        let t = view.nearest(spawn, 0.0).expect("a tree about the spawn");
        let point = t.base + t.turn * DVec3::new(0.0, 0.0, 0.7);
        let member = view.member_at(point).expect("the stem at the point");
        let species = &view.forest.species[usize::from(t.species)];
        assert_eq!(member.material, species.wood, "its own wood");
        // The member's radius is the drawn surface radius at that height
        // (flare included), not the analytic stem_only taper: measured
        // 0.439 vs 0.331 m at 0.7 m on this flared tree (pre-existing
        // failure on the base commit, same numbers; GS-9 report).
        let grown = view.forest.grow(&t);
        assert!(
            (member.radius - grown.surface_radius(0.7)).abs() < 0.03,
            "its radius {} against {}",
            member.radius,
            grown.surface_radius(0.7)
        );
        let axial = |p: DVec3| (t.turn.conjugate() * (p - t.base)).z;
        assert!(
            axial(member.a) < 0.7 && axial(member.b) > 0.7,
            "the stem about the blow: {}..{}",
            axial(member.a),
            axial(member.b)
        );
        assert!(
            view.member_at(point + DVec3::X * 50.0).is_none(),
            "no stem there"
        );
    }
}
