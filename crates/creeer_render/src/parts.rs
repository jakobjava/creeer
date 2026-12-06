//! Parts' meshes (G2.11, ADR-0041): the unit primitives' levels of detail (`primitives.rs`) with
//! their faces naming palette tokens, so a pole, a sawn board or a log is drawn with the full
//! surface of `art-style.md` §6 (its wood's grain, edge wear, age and grime), the same mesh at
//! every size. A part's place, tone and taper are its instance's ([`crate::Material::part`]).

use crate::mesh::MeshData;
use crate::primitives::{box_levels, cylinder_levels, sphere_levels};
use crate::vertex::{Grain, MeshVertex};
use creeer_math::glam::Vec3;

/// What a round part's faces are: its side's token and grain, its ends' (the caps across its
/// Y axis), and a token drawn over its side in patches, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Faces {
    pub side: (u16, Grain),
    pub ends: (u16, Grain),
    pub marks: Option<u16>,
}

impl Faces {
    /// A part of one wood all over, worked round: a pole, a peg, a haft.
    pub fn round(token: u16) -> Self {
        Self {
            side: (token, Grain::Round),
            ends: (token, Grain::Round),
            marks: None,
        }
    }

    /// A log or a branch: bark of `bark` (with `marks`) on its side, `cut` wood on its ends.
    pub fn log(bark: u16, cut: u16, marks: Option<u16>) -> Self {
        Self {
            side: (bark, Grain::Bark),
            ends: (cut, Grain::Round),
            marks,
        }
    }
}

/// A vertex whose normal leans this far along Y (its cosine) is an end's (a cap's, or the
/// half of a rim nearer it).
const END: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The unit cylinder's levels (along Y, 1 m across and long) as a round part with `faces`.
pub fn cylinder(faces: Faces) -> Vec<(MeshData, f32)> {
    retoken(cylinder_levels(), |v| {
        let (token, grain) = if v.normal[1].abs() >= END {
            faces.ends
        } else {
            faces.side
        };
        let marks = (grain == Grain::Bark).then_some(faces.marks).flatten();
        v.as_part(token, grain, marks)
    })
}

/// The unit box's levels as a sawn part of `token`, its grain along its longest side.
pub fn board(token: u16) -> Vec<(MeshData, f32)> {
    retoken(box_levels(), |v| v.as_part(token, Grain::Sawn, None))
}

/// The unit sphere's levels as a lump of `token` with no grain (foliage).
pub fn lump(token: u16) -> Vec<(MeshData, f32)> {
    retoken(sphere_levels(), |v| v.as_part(token, Grain::Solid, None))
}

/// The unit sphere's levels drawn in their instance's colour with the token pattern `pattern`
/// over them (`surface.wgsl`'s `PATTERN_*`): a stone in its rock's colour (rocks are the
/// palette's by data, `art-style.md` §3.1, not tokens).
pub fn patterned_sphere(pattern: u8) -> Vec<(MeshData, f32)> {
    retoken(sphere_levels(), |v| v.with_pattern(pattern))
}

/// The pattern of a coarse-grained rock (`surface.wgsl`'s `PATTERN_CRYSTALS`): no palette
/// token's, the stone's speckle with crystals a few millimetres across (granite's).
pub const CRYSTALS: u8 = 10;

/// The unit box's levels drawn in their instance's colour with the token pattern `pattern` over
/// them: a dressed stone block in its rock's colour, its arrises rounded as the sandbox's boxes
/// are (G2.11 L2).
pub fn patterned_box(pattern: u8) -> Vec<(MeshData, f32)> {
    retoken(box_levels(), |v| v.with_pattern(pattern))
}

/// How square a sack is seen from above, and how full it is seen from its side: the exponents of
/// its superellipsoid (Barr 1981: 1 an ellipsoid, towards 0 a box). A filled sack lying flat is
/// a cushion: nearly square in plan, its sides bulging and rounded into its top and bottom.
const SACK_PLAN: f32 = 0.3;
const SACK_SIDE: f32 = 0.7;

/// A filled sack lying flat (G2.11 L2): a cushion filling the unit box (Barr's superellipsoid
/// with exponents [`SACK_PLAN`] and [`SACK_SIDE`]), in levels as the sphere's, drawn in its
/// instance's colour with the token pattern `pattern` over it (its cloth's weave). It stays
/// within the box it is scaled to, the block the sack is simulated as.
pub fn sack(pattern: u8) -> Vec<(MeshData, f32)> {
    // Signed power, as superellipsoids take it.
    let power = |x: f32, e: f32| x.signum() * x.abs().powf(e);
    (sphere_levels().into_iter())
        .map(|(mut mesh, error)| {
            for v in &mut mesh.vertices {
                // The sphere's point as latitude and longitude: (cos φ cos θ, sin φ, cos φ sin θ).
                let p = Vec3::from(v.position) * 2.0;
                let ring = p.x.hypot(p.z);
                let (cos_t, sin_t) = if ring > 1e-6 {
                    (p.x / ring, p.z / ring)
                } else {
                    (1.0, 0.0)
                };
                let at = |e1: f32, e2: f32| {
                    Vec3::new(
                        power(ring, e1) * power(cos_t, e2),
                        power(p.y, e1),
                        power(ring, e1) * power(sin_t, e2),
                    )
                };
                let position = at(SACK_SIDE, SACK_PLAN) * 0.5;
                // Its normal: the same form with the exponents 2 − e (Barr 1981).
                let normal = at(2.0 - SACK_SIDE, 2.0 - SACK_PLAN).normalize_or(Vec3::Y);
                *v = MeshVertex::plain(position.into(), normal.into()).with_pattern(pattern);
            }
            // Squarer than a sphere: its facets stray further from it (about twice, measured
            // on the corners of the plan).
            (mesh, 2.0 * error)
        })
        .collect()
}

fn retoken(
    levels: Vec<(MeshData, f32)>,
    each: impl Fn(MeshVertex) -> MeshVertex,
) -> Vec<(MeshData, f32)> {
    (levels.into_iter())
        .map(|(mut mesh, error)| {
            for v in &mut mesh.vertices {
                *v = each(*v);
            }
            (mesh, error)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log's caps are its cut wood's, its side its bark's with the marks, every level alike;
    /// a board is sawn all over; each keeps its primitive's levels and bevels.
    #[test]
    fn a_part_s_faces_name_their_tokens() {
        let levels = cylinder(Faces::log(3, 9, Some(4)));
        assert_eq!(levels.len(), cylinder_levels().len());
        for (mesh, _) in &levels {
            for v in &mesh.vertices {
                assert!(v.is_part());
                let token = v.material & 0x7fff;
                let grain = (v.detail >> 8) & 0xff;
                if v.normal[1].abs() > 0.99 {
                    assert_eq!((token, grain), (9, Grain::Round as u32), "a cap");
                    assert!(v.grain[0] < 0.0, "no marks on the cut");
                } else if v.normal[1].abs() < 0.01 {
                    assert_eq!((token, grain), (3, Grain::Bark as u32), "the side");
                    assert!((v.grain[0] - 4.0).abs() < 1e-6, "marked");
                }
            }
        }
        let boards = board(2);
        assert!(
            !boards[0].0.vertices[0].is_bevelled(),
            "the sharp level stays sharp"
        );
        assert!(boards[1].0.vertices.iter().all(MeshVertex::is_bevelled));
        assert!(
            (boards.iter().flat_map(|(m, _)| &m.vertices))
                .all(|v| v.material & 0x7fff == 2 && (v.detail >> 8) & 0xff == Grain::Sawn as u32)
        );
        // A sack fills the box it is simulated as and stays within it, its normals outward; a
        // dressed block is the sandbox's box in its pattern.
        for (level, (mesh, _)) in sack(5).into_iter().enumerate() {
            let (mut reach, mut within, mut outward) = (Vec3::ZERO, true, true);
            for v in &mesh.vertices {
                let (p, n) = (Vec3::from(v.position), Vec3::from(v.normal));
                reach = reach.max(p.abs());
                within &= p.abs().max_element() <= 0.5 + 1e-5;
                outward &= p.length() < 1e-6 || n.dot(p) > 0.0;
                assert_eq!((v.detail >> 8) & 0xff, 5, "the weave");
            }
            assert!(within && outward, "{reach}");
            // (The coarsest level, six segments around and three rings, has no vertex a quarter
            // turn round nor on its equator.)
            let least = if level == 0 { 0.4 } else { 0.47 };
            assert!(
                reach.min_element() > least,
                "level {level} fills its box: {reach}"
            );
        }
        assert!(
            patterned_box(4)[1]
                .0
                .vertices
                .iter()
                .all(|v| v.is_bevelled())
        );
        let stone = patterned_sphere(4);
        assert!(
            stone[0]
                .0
                .vertices
                .iter()
                .all(|v| !v.is_part() && (v.detail >> 8) & 0xff == 4)
        );
    }
}
