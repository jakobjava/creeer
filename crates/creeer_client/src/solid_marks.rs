//! Drawn marks on a solid (`solid_meshes.rs`'s path, ADR-0046 addendum):
//! each mark is a thin ribbon on the simulated surface, offset 0.3 mm off
//! it along the nearest face normal so it never z-fights (LAWS 4: drawn
//! marks sit on the simulated surface). Batched per style class — dark
//! scribe/prick ribbons in one mesh, pale chalk in another — no per-mark
//! allocation in the frame path (the mesh is rebuilt only when the
//! solid's spec bytes change, as every other solid mesh).

use crate::solid_meshes::{SolidPaint, grain_to_up};
use creeer_math::glam::{DQuat, DVec3};
use creeer_render::{MeshData, MeshVertex};
use creeer_sim::solid::{Mark, Shaved, SolidBody};

/// How far a drawn mark floats off its face (m): 0.3 mm, past depth
/// precision at bench distances, under a fingernail's notice.
pub(crate) const MARK_OFFSET_M: f64 = 0.0003;
/// Half-width of a scribe/prick ribbon (m): a knife line is 0.2–0.5 mm
/// wide in the wood (research §1.3), a point's wider, the wood crushed
/// beside it: 0.8 mm. (At 0.5 it was under a pixel from where one saws
/// along it, and broke up into dashes: ADR-0134.)
const LINE_HALF_M: f64 = 0.0004;
/// Half-width of a prick dot's square (m): a 1 mm awl prick, read at arm's
/// length.
const PRICK_HALF_M: f64 = 0.0005;
/// Half-width of a chalk ribbon (m): chalk rubs a few mm wide.
const CHALK_HALF_M: f64 = 0.0015;
/// Half-width of a charcoal line, a soft stick's, and of the smudge about it once rubbed (m).
const COAL_HALF_M: f64 = 0.0008;
const SMUDGE_HALF_M: f64 = 0.0032;
/// How much higher than its smudge a charcoal line is drawn (m).
const OVER_SMUDGE_M: f64 = 0.0002;

/// How a solid's own frame is turned to the one its meshes are built in (grain up).
pub(crate) fn to_drawn(solid: &SolidBody, paint: &SolidPaint) -> DQuat {
    (paint.bark_token.is_some() || paint.cut_token.is_some())
        .then_some(solid.grain)
        .flatten()
        .map_or(DQuat::IDENTITY, grain_to_up)
}

/// How marks are drawn: which mesh, in which colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// Scribed lines, pricks and charcoal.
    Dark,
    Chalk,
    /// Rubbed charcoal.
    Smudge,
}

impl Look {
    fn of(style: u8) -> Self {
        match style {
            creeer_sim::solid::MARK_CHALK => Self::Chalk,
            creeer_sim::solid::MARK_SMUDGE => Self::Smudge,
            _ => Self::Dark,
        }
    }
}

/// The mesh of `solid`'s marks of one `look`, in the same canonical (grain-up)
/// frame [`crate::solid_meshes::solid_to_meshes`] builds, so one instance
/// frame draws all of a solid's meshes. Empty when the solid carries no
/// mark of the class.
pub(crate) fn marks_to_mesh(solid: &SolidBody, paint: &SolidPaint, look: Look) -> MeshData {
    let turn = to_drawn(solid, paint);
    let cells = solid.cells();
    let mut mesh = MeshData::default();
    for mark in &solid.marks {
        if Look::of(mark.style) != look {
            continue;
        }
        push_mark(
            &mut mesh,
            (&cells, &solid.shaved),
            mark,
            turn,
            solid.grain_origin,
        );
    }
    mesh
}

/// One mark as a ribbon quad (a square for a dot): endpoints lifted off
/// the nearest face by [`MARK_OFFSET_M`], spread across the face by the
/// style width, normals the face's.
fn push_mark(
    mesh: &mut MeshData,
    (cells, shaved): (&[creeer_sim::solid::ConvexCell], &[Shaved]),
    mark: &Mark,
    turn: DQuat,
    origin: DVec3,
) {
    let mid = (mark.a + mark.b) * 0.5;
    let normal = nearest_face_normal(cells, mid);
    let lift = -normal * crate::solid_shaved::lies(shaved, normal, mark.a, mark.b);
    let over = if mark.style == creeer_sim::solid::MARK_COAL {
        OVER_SMUDGE_M
    } else {
        0.0
    };
    let lift = lift + normal * over;
    let a = mark.a + lift;
    let b = mark.b + lift;
    let n = (turn * normal).normalize_or(DVec3::Z);
    let (u, v) = if mark.a == mark.b {
        // A dot: a small square in the face plane.
        let u = normal.any_orthonormal_vector();
        (u, normal.cross(u))
    } else {
        let dir = (b - a).normalize_or(normal.any_orthonormal_vector());
        let u = dir
            .cross(normal)
            .normalize_or(normal.any_orthonormal_vector());
        (u, dir)
    };
    let half = match mark.style {
        creeer_sim::solid::MARK_PRICK => PRICK_HALF_M,
        creeer_sim::solid::MARK_CHALK => CHALK_HALF_M,
        creeer_sim::solid::MARK_COAL => COAL_HALF_M,
        creeer_sim::solid::MARK_SMUDGE => SMUDGE_HALF_M,
        _ => LINE_HALF_M,
    };
    // A segment's ribbon runs corner to corner across its width; a dot
    // (a == b) is the square its two in-plane axes span.
    let quad = if mark.a == mark.b {
        [
            a - u * half - v * half,
            a + u * half - v * half,
            a + u * half + v * half,
            a - u * half + v * half,
        ]
    } else {
        [a - u * half, a + u * half, b + u * half, b - u * half]
    };
    let base = u32::try_from(mesh.vertices.len()).unwrap_or(0);
    for p in quad {
        let pv = (turn * (p - origin)).as_vec3();
        mesh.vertices
            .push(MeshVertex::plain(pv.to_array(), n.as_vec3().to_array()));
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// The outward normal of the face a surface point lies on: among the
/// faces of the cells containing it (the laid point is on one of their
/// planes), the one whose plane it is nearest; falling back to the
/// nearest plane of any face when float error puts it in no cell.
fn nearest_face_normal(cells: &[creeer_sim::solid::ConvexCell], p: DVec3) -> DVec3 {
    let inside = |c: &creeer_sim::solid::ConvexCell| {
        c.faces.iter().all(|f| f.normal.dot(p) <= f.offset + 1e-6)
    };
    let host: Vec<&creeer_sim::solid::ConvexCell> = cells.iter().filter(|c| inside(c)).collect();
    let pool: Vec<&creeer_sim::solid::ConvexFace> = if host.is_empty() {
        cells.iter().flat_map(|c| c.faces.iter()).collect()
    } else {
        host.iter().flat_map(|c| c.faces.iter()).collect()
    };
    pool.into_iter()
        .min_by(|x, y| {
            (x.normal.dot(p) - x.offset)
                .abs()
                .total_cmp(&(y.normal.dot(p) - y.offset).abs())
        })
        .map_or(DVec3::Z, |f| f.normal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid_meshes::{HeightMode, plain_paints};
    use creeer_sim::solid::{FaceSurface, MARK_CHALK, MARK_LINE, MARK_PRICK};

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

    #[test]
    fn marks_draw_on_the_surface_offset_and_batched_by_class() {
        let mut solid = SolidBody::from_base(
            creeer_sim::solid::SolidBase::Box {
                half: DVec3::new(0.2, 0.1, 0.025),
                surface: FaceSurface::CutWood,
            },
            "spruce_green",
            800.0,
            Some(DVec3::X),
        );
        let top = |x: f64, y: f64| DVec3::new(x, y, 0.025);
        assert!(solid.lay_mark(top(-0.15, 0.0), top(0.15, 0.0), MARK_LINE));
        assert!(solid.lay_mark(top(0.0, 0.05), top(0.0, 0.05), MARK_PRICK));
        assert!(solid.lay_mark(top(-0.1, -0.05), top(0.1, -0.05), MARK_CHALK));
        let paint = paint();
        let dark = marks_to_mesh(&solid, &paint, Look::Dark);
        let chalk = marks_to_mesh(&solid, &paint, Look::Chalk);
        println!(
            "marks render: {} dark segments, {} chalk segments",
            dark.indices.len() / 6,
            chalk.indices.len() / 6
        );
        assert_eq!(dark.indices.len() / 6, 2, "line + prick batched together");
        assert_eq!(chalk.indices.len() / 6, 1, "chalk in its own mesh");
        // Every vertex sits MARK_OFFSET_M off the top face (z = 25.3 mm):
        // on the simulated surface, never sunk into it, never floating free.
        for v in dark.vertices.iter().chain(&chalk.vertices) {
            let z = f64::from(v.position[2]);
            assert!(
                (z - (0.025 + MARK_OFFSET_M)).abs() < 1e-6,
                "vertex z {z} is not on the offset surface"
            );
        }
        // An unmarked solid builds empty meshes (the caller drops them).
        let bare = SolidBody::from_base(
            creeer_sim::solid::SolidBase::Box {
                half: DVec3::new(0.2, 0.1, 0.025),
                surface: FaceSurface::CutWood,
            },
            "spruce_green",
            800.0,
            Some(DVec3::X),
        );
        assert!(marks_to_mesh(&bare, &paint, Look::Dark).indices.is_empty());
    }
}
