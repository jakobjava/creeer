//! A chamber board's matter, from either registry (G3.2 live hinge
//! boards): a loose solid in `solids.bodies`, or a single-part built
//! structure's `PartSolid` in `building.part_solids`. The view carries
//! the board's measured geometry in the body's node-0 local frame, so
//! the chamber scan drives a hinged built plank exactly as it drives
//! a loose solid board (LAWS 1: one kind of matter, one measure).
//!
//! PartSolid local frame (building_part_solid.rs): grain +Z from the
//! part's birth start, +X the section's y (the part's up), +Y its z.
//! Into the body node-0 frame: +Z the chord from the part chain's
//! start node, +X = member frame y, +Y = member frame z, origin the
//! birth start (start node back by origin_z along the chord), then
//! node-0 local by the node-0 turn.

use super::*;
use creeer_sim::chamber::Station;
use creeer_sim::chamber::form::measure_board;

/// One board's measured matter in its body's node-0 local frame.
pub(super) struct BoardView {
    /// Mass (kg).
    pub(super) mass_kg: f64,
    /// Centroid in node-0 local coordinates (m).
    pub(super) centroid: DVec3,
    pub(super) stations: Vec<Station>,
    pub(super) board_length_m: f64,
    pub(super) thickness_m: f64,
    /// Node-0 local unit direction of the board's along axis.
    pub(super) along: DVec3,
    /// Node-0 local unit direction of its thickness axis.
    pub(super) thickness_dir: DVec3,
}

impl ServerWorld {
    /// `id`'s board matter as a measured view, loose or single-part
    /// built; `None` where it carries no single board slab.
    pub(super) fn board_view(&self, id: EntityId) -> Option<BoardView> {
        if let Some(solid) = self.solids.bodies.get(&id) {
            let m = measure_board(solid)?;
            let (mass, centre, _) = solid.mass_properties();
            return Some(BoardView {
                mass_kg: mass,
                centroid: centre,
                stations: m.stations.clone(),
                board_length_m: m.board_length_m,
                thickness_m: m.thickness_m,
                along: axis_unit(m.along_axis, 1.0),
                thickness_dir: axis_unit(m.thickness_axis, 1.0),
            });
        }
        let parts = self.building.part_solids.get(&id)?;
        if parts.len() != 1 {
            return None; // not one slab: fastened matter, or cut in pieces
        }
        let part = &parts[0];
        let i = self.index(id)?;
        let s = &self.world.bodies[i].structure;
        let chain = super::building_cut::part_chain(s, &part.elements);
        let link = chain.first()?;
        let frame = s.member_frame(link.e)?;
        let (pa, pb) = (s.position[frame.a], s.position[frame.b]);
        let chord = (pb - pa).normalize_or(DVec3::Z);
        // PartSolid local axes as world columns: +X section y, +Y
        // section z, +Z the chord from the start node. The part's
        // birth start (local z = 0) stands origin_z back along the
        // chord from the start node (contact_work/resolve.rs).
        let (x, y, z) = (frame.y, frame.z, chord);
        let origin = pa - chord * part.origin_z;
        let q = s.orientation[0].conjugate();
        let p0 = s.position[0];
        let at = |p: DVec3| q * (origin + x * p.x + y * p.y + z * p.z - p0);
        let dir = |axis: usize| -> DVec3 {
            let w = match axis {
                0 => x,
                1 => y,
                _ => z,
            };
            (q * w).normalize_or(DVec3::Z)
        };
        let solid = &part.solid;
        let m = measure_board(solid)?;
        let (mass, centre, _) = solid.mass_properties();
        Some(BoardView {
            mass_kg: mass,
            centroid: at(centre),
            stations: m.stations.clone(),
            board_length_m: m.board_length_m,
            thickness_m: m.thickness_m,
            along: dir(m.along_axis),
            thickness_dir: dir(m.thickness_axis),
        })
    }
}

impl ServerWorld {
    /// `id`'s matter as (mass kg, world centroid) for a chamber load,
    /// loose or a single-part built structure; `None` where it carries
    /// no single slab (multi-member matter weighs nothing here).
    pub(super) fn load_matter(&self, id: EntityId) -> Option<(f64, DVec3)> {
        if let Some(solid) = self.solids.bodies.get(&id) {
            let (mass, centre, _) = solid.mass_properties();
            let Some((pos, turn)) = self.pose(id) else {
                return None;
            };
            return Some((mass, pos + turn * centre));
        }
        let view = self.board_view(id)?;
        let Some((pos, turn)) = self.pose(id) else {
            return None;
        };
        Some((view.mass_kg, pos + turn * view.centroid))
    }
}

/// One of the node-0 frame's basis axes, signed (the loose-solid
/// convention: axis index j is basis j, `+` its positive end).
fn axis_unit(axis: usize, sign: f64) -> DVec3 {
    [DVec3::X, DVec3::Y, DVec3::Z][axis] * sign
}
