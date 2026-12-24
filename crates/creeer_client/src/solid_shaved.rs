//! Where an edge has been over the wood (`creeer_sim::solid::Shaved`, ADR-0130): fresh wood,
//! drawn a hair off the face it is on and cut to that face's outline, so a push shows at once
//! exactly what it took.

use crate::solid_marks::{MARK_OFFSET_M, to_drawn};
use crate::solid_meshes::SolidPaint;
use creeer_math::glam::{DQuat, DVec3};
use creeer_render::{MeshData, MeshVertex};
use creeer_sim::solid::{ConvexCell, ConvexFace, SolidBody};

/// How squarely a strip lies on its face, and how far off it (m).
const FLAT: f64 = 0.999;
const NEAR: f64 = 1.0e-3;

/// The mesh of `solid`'s shaved strips, in the frame `solid_meshes::solid_to_meshes` builds.
pub(crate) fn shaved_to_mesh(solid: &SolidBody, paint: &SolidPaint) -> MeshData {
    let mut mesh = MeshData::default();
    push_shaved(&mut mesh, solid, to_drawn(solid, paint), solid.grain_origin);
    mesh
}

/// Adds them in the frame turned by `turn` about `origin`.
fn push_shaved(mesh: &mut MeshData, solid: &SolidBody, turn: DQuat, origin: DVec3) {
    let cells = solid.cells();
    for s in &solid.shaved {
        let Some(normal) = (s.to - s.from).cross(s.half).try_normalize() else {
            continue;
        };
        let strip = [
            s.from - s.half,
            s.to - s.half,
            s.to + s.half,
            s.from + s.half,
        ];
        for (cell, face) in cells
            .iter()
            .flat_map(|c| c.faces.iter().map(move |f| (c, f)))
        {
            let square = face.normal.dot(normal);
            if square.abs() < FLAT || (face.normal.dot(s.to) - face.offset).abs() > NEAR {
                continue;
            }
            let mut ring = clipped(strip.to_vec(), cell, face);
            if square < 0.0 {
                ring.reverse();
            }
            push_ring(mesh, &ring, face, turn, origin);
        }
    }
}

/// `ring`, on the plane of `face`, cut to that face's outline.
fn clipped(ring: Vec<DVec3>, cell: &ConvexCell, face: &ConvexFace) -> Vec<DVec3> {
    let mut ring: Vec<DVec3> = (ring.into_iter())
        .map(|p| p + face.normal * (face.offset - face.normal.dot(p)))
        .collect();
    for side in &cell.faces {
        if side.normal.dot(face.normal) > FLAT {
            continue;
        }
        let out = |p: DVec3| side.normal.dot(p) - side.offset;
        let mut kept = Vec::with_capacity(ring.len() + 1);
        for (k, &a) in ring.iter().enumerate() {
            let b = ring[(k + 1) % ring.len()];
            let (da, db) = (out(a), out(b));
            if da <= 0.0 {
                kept.push(a);
            }
            if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
                kept.push(a + (b - a) * (da / (da - db)));
            }
        }
        ring = kept;
    }
    ring
}

fn push_ring(mesh: &mut MeshData, ring: &[DVec3], face: &ConvexFace, turn: DQuat, origin: DVec3) {
    if ring.len() < 3 {
        return;
    }
    let base = u32::try_from(mesh.vertices.len()).unwrap_or(0);
    let n = (turn * face.normal).as_vec3().to_array();
    for p in ring {
        let at = turn * (*p + face.normal * MARK_OFFSET_M - origin);
        mesh.vertices
            .push(MeshVertex::plain(at.as_vec3().to_array(), n));
    }
    for k in 1..u32::try_from(ring.len()).unwrap_or(0) - 1 {
        mesh.indices
            .extend_from_slice(&[base, base + k, base + k + 1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creeer_sim::solid::{FaceSurface, Shaved, SolidBase};

    /// A push past the end's edges shows on the end alone, right way out, as wide as it was.
    #[test]
    fn a_shaving_shows_on_its_face_only() {
        let half = DVec3::new(0.2, 0.011, 0.045);
        let mut solid = SolidBody::from_base(
            SolidBase::Box {
                half,
                surface: FaceSurface::CutWood,
            },
            "spruce_c24",
            450.0,
            Some(DVec3::X),
        );
        solid.shaved.push(Shaved {
            from: DVec3::new(0.2, 0.0, -0.06),
            to: DVec3::new(0.2, 0.0, 0.01),
            half: DVec3::Y * 0.0475,
            depth: 2e-4,
        });
        let mut mesh = MeshData::default();
        push_shaved(&mut mesh, &solid, DQuat::IDENTITY, DVec3::ZERO);
        let at = |i: u32| DVec3::from_array(mesh.vertices[i as usize].position.map(f64::from));
        let mut area = DVec3::ZERO;
        for t in mesh.indices.chunks(3) {
            area += (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0])) * 0.5;
        }
        assert!(
            (area - DVec3::X * (0.022 * 0.055)).length() < 1e-7,
            "{area}"
        );
        assert!(mesh.vertices.iter().all(|v| v.position[2] < 0.0101));
    }
}
