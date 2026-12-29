//! How little light gets into a narrow cut: the wall of a kerf has the other a millimetre before
//! it, so hardly any sky reaches it, and a saw cut is a dark line on the wood from any side. (On a
//! face in shade, where the screen's own occlusion is far too coarse for a millimetre, it was the
//! face's colour: one could not see where one had sawn; 2026-12-26.)

use creeer_math::glam::DVec3;
use creeer_render::MeshVertex;
use creeer_sim::solid::{ConvexCell, ConvexFace, FaceSurface, SolidBody};

/// Another face as near before it as this (m) shades it; and how far in from a face's own edge that
/// is looked for (of the way to its middle): at the edge itself there is a next piece of wood.
const NARROW: f64 = 0.012;
const INWARD: f64 = 0.02;
/// The least of the light that gets in (the sky seen from inside a slot ten times as deep as wide).
const LEAST: f64 = 0.08;

/// How open to the light `face` of `cell` in `solid` is at each corner of its ring (0 to 1).
pub(crate) fn open(solid: &SolidBody, cell: &ConvexCell, face: &ConvexFace) -> Vec<f32> {
    let corners = || face.ring.iter().map(|&k| cell.vertices[k]);
    // (Only what was cut has a cut before it; an uncut board has none to look for.)
    if !matches!(face.surface, FaceSurface::CutWood | FaceSurface::Split) || solid.cells().len() < 2
    {
        return vec![1.0; face.ring.len()];
    }
    #[allow(clippy::cast_precision_loss)] // a face's few corners
    let middle = corners().sum::<DVec3>() / face.ring.len() as f64;
    corners()
        .map(|p| {
            let from = p.lerp(middle, INWARD) + face.normal * 1e-6;
            let met = solid.raycast(from, face.normal, NARROW);
            let share = met.map_or(1.0, |m| (m.distance / NARROW).max(LEAST));
            #[allow(clippy::cast_possible_truncation)] // 0 to 1
            let share = share as f32;
            share
        })
        .collect()
}

/// The last vertices of `mesh`, one for each of `open`, as open to the light as that.
pub(crate) fn shade(mesh: &mut [MeshVertex], open: &[f32]) {
    let first = mesh.len().saturating_sub(open.len());
    for (v, share) in mesh[first..].iter_mut().zip(open) {
        if *share < 1.0 {
            *v = v.shaded(*share);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_sim::solid::{SolidBase, SolidCut};

    /// The walls of a saw cut are dark, and nothing else of the board is.
    #[test]
    fn a_saw_cut_is_dark_inside() {
        let mut board = SolidBody::from_base(
            SolidBase::Box {
                half: DVec3::new(0.16, 0.011, 0.16),
                surface: FaceSurface::CutWood,
            },
            "spruce_c24",
            500.0,
            Some(DVec3::X),
        );
        let slot = SolidCut::Plane {
            point: DVec3::new(0.02, 0.0, 0.0),
            normal: DVec3::X,
            kerf: 0.001,
            extent: None,
            surface: FaceSurface::CutWood,
        };
        board.apply_message(1, slot).expect("cut");
        let (mut dark, mut light) = (0, 0);
        for cell in board.cells().iter() {
            for face in &cell.faces {
                let x = cell.vertices[face.ring[0]].x;
                let wall = face.normal.x.abs() > 0.99 && (x - 0.02).abs() < 1e-3;
                for share in open(&board, cell, face) {
                    if wall {
                        assert!(share < 0.1, "a wall of it: {share}");
                        dark += 1;
                    } else {
                        assert!(share > 0.99, "{:?}: {share}", face.normal);
                        light += 1;
                    }
                }
            }
        }
        assert!(dark == 8 && light == 40, "{dark} dark, {light} light");
    }
}
