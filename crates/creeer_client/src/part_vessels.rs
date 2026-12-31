//! The meshes of open vessels, made as they are first seen (ADR-0169): each size, wall and
//! matter its own, its rims round.

use super::*;

impl crate::physics_sandbox::PhysicsSnapshot {
    /// Every thing drawn: those lying, standing or carried, and those in people's hands.
    pub fn all_things(&self) -> impl Iterator<Item = &crate::part_view::Thing> {
        let held = self.people.iter().flat_map(|p| &p.in_hand);
        self.things.iter().chain(held)
    }
}

impl PartMeshes {
    /// Registers in `arena` the mesh of each vessel among `things` that has none yet.
    pub fn prepare<'a>(
        &mut self,
        arena: &mut MeshArena,
        things: impl IntoIterator<Item = &'a crate::part_view::Thing>,
    ) {
        use crate::part_view::{Form, Made};
        for thing in things {
            let (Form::Vessel(half, wall), Made::Colour(c)) = (thing.form, thing.made) else {
                continue;
            };
            let Some(key) = self.vessel_key(half, wall, c) else {
                continue;
            };
            self.vessels.entry(key).or_insert_with(|| {
                #[allow(clippy::cast_possible_truncation)] // render-space sizes
                let wall = wall as f32;
                arena.add(&creeer_render::vessel::vessel(half.as_vec3(), wall, key.0))
            });
        }
    }

    fn vessel_key(
        &self,
        half: creeer_math::glam::DVec3,
        wall: f64,
        colour: [u8; 3],
    ) -> Option<VesselKey> {
        #[allow(clippy::cast_possible_truncation)] // metres in tenths of a millimetre
        let whole = |m: f64| (m * 1e4).round() as i64;
        let token = self.material(colour)?;
        Some((token, [half.x, half.y, half.z, wall].map(whole)))
    }

    /// The vessel of `half` extents and `wall` of the material coloured `colour`, if it is made.
    pub fn vessel_of(
        &self,
        half: creeer_math::glam::DVec3,
        wall: f64,
        colour: [u8; 3],
    ) -> Option<MeshId> {
        (self.vessels.get(&self.vessel_key(half, wall, colour)?)).copied()
    }
}
