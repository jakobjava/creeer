//! Faces two cells of one solid share (`solid_meshes.rs`): a shared face is the
//! internal bond face between neighbouring cells (ARCHITECTURE §1), never a
//! surface, so the mesher does not draw it. Every stem recipe tags both caps of
//! every frustum cell `CutWood`; without this rule the mesher drew those caps at
//! every ring boundary, showing as end-grain rings wherever the bark tube was
//! open (foot, seam, notch interior).
//!
//! The derivation is sim's own (`SolidBody::shared_face_pairs`, `solid/bonds.rs`
//! — the same pairing the bond graph aggregates, one path, LAWS 12): drawn
//! faces and bonded faces cannot disagree (LAWS 4). Coverage is accumulated
//! per face against the face's OWN area: a face neighbours may jointly cover
//! (several smaller faces on the same plane) culls only when ≥99% of itself is
//! covered, so a partly-shared face keeps its exposed remainder.

use creeer_sim::solid::SolidBody;

/// Which faces of `solid`'s cells (per cell, per face) are internal: covered
/// to ≥99% of their own area by faces of neighbouring cells. Faces in
/// different solids are never compared: severed pieces mesh in their own
/// calls, where their cut faces are exterior by construction.
pub(crate) fn shared_faces(solid: &SolidBody) -> Vec<Vec<bool>> {
    let cells = solid.cells();
    let mut coverage: Vec<Vec<f64>> = cells.iter().map(|c| vec![0.0; c.faces.len()]).collect();
    for pair in solid.shared_face_pairs() {
        coverage[usize::from(pair.cell_a)][usize::from(pair.face_a)] += pair.area;
        coverage[usize::from(pair.cell_b)][usize::from(pair.face_b)] += pair.area;
    }
    cells
        .iter()
        .enumerate()
        .map(|(ci, cell)| {
            cell.faces
                .iter()
                .enumerate()
                .map(|(fi, _)| {
                    let covered = coverage[ci][fi];
                    covered > 0.0 && covered >= 0.99 * cell.face_area(fi)
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::solid_meshes::{HeightMode, SolidPaint, plain_paints, solid_to_meshes};
    use creeer_math::glam::DVec3;
    use creeer_sim::solid::{FaceSurface, SolidBody, shapes};

    fn paint() -> SolidPaint {
        let (bark_material, inner) = plain_paints(None, true);
        SolidPaint {
            face: None,
            bark_token: None,
            marks_token: None,
            bark_tone: 0.5,
            open_ends: false,
            height: HeightMode::Flat,
            cut_token: None,
            ring_width_m: 0.0018,
            sapwood_m: 0.09,
            bark_m: 0.008,
            bark_material,
            bark_heat: None,
            cut_material: inner,
            cut_heat: None,
            natural_material: inner,
            natural_heat: None,
        }
    }

    /// Coverage is judged against each face's OWN area: a big face half-covered
    /// by a smaller neighbour keeps its exposed remainder (it borders the
    /// void), while the small face, fully covered of itself, is internal and
    /// draws nothing. Culled against the smaller face instead, the big face's
    /// remainder vanished — a hole in a real surface (review blocker).
    #[test]
    fn a_partly_shared_face_still_draws_its_exposed_remainder() {
        // Big cell: +X face at x=0.1, 0.08 m² (y −0.2..0.2, z −0.1..0.1).
        let big = shapes::cell_box(DVec3::ZERO, DVec3::new(0.1, 0.2, 0.1), FaceSurface::CutWood)
            .expect("big cell");
        // Small cell: −X face at x=0.1, 0.04 m² (y −0.2..0, z −0.1..0.1) — it
        // covers the big face's lower half exactly, and nothing of its upper.
        let small = shapes::cell_box(
            DVec3::new(0.2, -0.1, 0.0),
            DVec3::new(0.1, 0.1, 0.1),
            FaceSurface::CutWood,
        )
        .expect("small cell");
        let solid = SolidBody::from_cells(vec![big, small], "oak", 700.0, None);
        let (_, cut, _, _) = solid_to_meshes(&solid, &paint());
        let mut remainder = false;
        for tri in cut.indices.as_chunks::<3>().0 {
            let vs: Vec<_> = tri
                .iter()
                .map(|&i| &cut.vertices[usize::try_from(i).expect("index")])
                .collect();
            let n = vs[0].normal;
            let cx = vs.iter().map(|v| f64::from(v.position[0])).sum::<f64>() / 3.0;
            let cy = vs.iter().map(|v| f64::from(v.position[1])).sum::<f64>() / 3.0;
            if (cx - 0.1).abs() < 1e-4 {
                assert!(
                    n[0] > 0.999,
                    "the small cell's covered face draws at the seam plane"
                );
                if cy > 0.05 {
                    remainder = true;
                }
            }
        }
        assert!(
            remainder,
            "the big face's exposed remainder (y > 0) must draw"
        );
    }
}
