//! How an editable [`SolidBody`] is meshed for looking at (`solid_view.rs`, ADR-0046 addendum).
//!
//! A solid's bark faces are drawn exactly as an uncut standing tree's trunk is: the species'
//! palette bark token (and its marks token) through the procedural tree-bark shader
//! (`MeshVertex::tree_bark`, `Material::tree`), with smooth area-weighted normals instead of
//! flat facets. Freshly cut faces are drawn as a log's cut ends are: the `wood_cut` token as a
//! round-grain part (`Grain::Round`), whose rings read as end grain across the grain and as
//! fibres along a split face. Everything is built in one canonical frame — the solid's grain
//! direction turned onto mesh +Y, the frame the tree-bark shader's pattern is written in — and
//! the caller composes the inverse turn into the instance frame, so no vertex is ever moved
//! relative to the physics solid it draws.

use creeer_math::glam::{DQuat, DVec3, Vec3};
use creeer_render::{Grain, MeshData, MeshVertex};
use creeer_sim::solid::{FaceSurface, SolidBody};
use std::collections::BTreeMap;

#[allow(unused_imports)] // BARK_LINEAR/linear_srgb are reached through this path by tests
pub(crate) use crate::solid_paint::{
    BARK_LINEAR, HeightMode, SolidPaint, ao_height, linear_srgb, plain_paints, trunk_height_mode,
};

/// The token a log's cut ends and a stump are drawn in (`part_meshes.rs`'s cut, `art-style.md`
/// §3.4): solid cut faces name it too, so a fresh saw cut looks like a log end everywhere.
pub(crate) const CUT_TOKEN: &str = "wood_cut";

/// The turn taking a solid's grain direction onto mesh +Y (its canonical frame), exact for
/// the axis-aligned grains every solid builder makes (a stem's +Z, a box's longest side);
/// the shortest arc for any other direction. A proper rotation, so winding is preserved.
pub(crate) fn grain_to_up(grain: DVec3) -> DQuat {
    let up = DVec3::Y;
    if grain.dot(DVec3::Z).abs() > 0.9 {
        // +Z (a stem) onto +Y, or -Z onto +Y: a quarter turn about X.
        let s = if grain.z >= 0.0 { -1.0 } else { 1.0 };
        DQuat::from_rotation_x(s * std::f64::consts::FRAC_PI_2)
    } else if grain.dot(DVec3::X).abs() > 0.9 {
        // ±X onto +Y: a quarter turn about Z.
        let s = if grain.x >= 0.0 { 1.0 } else { -1.0 };
        DQuat::from_rotation_z(s * std::f64::consts::FRAC_PI_2)
    } else if grain.dot(up).abs() > 0.9 {
        if grain.y >= 0.0 {
            DQuat::IDENTITY
        } else {
            DQuat::from_rotation_x(std::f64::consts::PI)
        }
    } else {
        DQuat::from_rotation_arc(grain.normalize_or(up), up)
    }
}

/// A bark face gathered for welding: its ring's positions (canonical m) and quantised keys,
/// its (canonical) normal and its area (m², the smoothing weight).
struct BarkFace {
    keys: Vec<(i32, i32, i32)>,
    positions: Vec<Vec3>,
    normal: Vec3,
    weight: f64,
}

/// One welded bark vertex so far: area-weighted normal sum, its first face's normal (the
/// crease test's reference), and whether faces meeting here turn too sharply to smooth.
#[derive(Default)]
struct Weld {
    sum: DVec3,
    first: Vec3,
    sharp: bool,
    slot: Option<u32>,
}

/// Builds a solid's bark (smooth), cut and natural (flat) meshes in its canonical frame,
/// with the turn taking canonical back to the solid's frame (`to_mesh`, composed into the
/// instance frame by the caller), and where an edge has just been over it (`solid_shaved.rs`).
/// Empty buckets come back empty; the caller drops them.
pub(crate) fn solid_meshes(
    solid: &SolidBody,
    paint: &SolidPaint,
) -> (MeshData, MeshData, MeshData, MeshData, DQuat) {
    // Canonical only when the look needs the grain axis up: tree bark, or round-grain cuts.
    let to_canonical = (paint.bark_token.is_some() || paint.cut_token.is_some())
        .then_some(solid.grain)
        .flatten()
        .map(grain_to_up);
    let (turn, to_mesh) = match to_canonical {
        Some(r) => (r, r.conjugate()),
        None => (DQuat::IDENTITY, DQuat::IDENTITY),
    };
    let origin = solid.grain_origin;
    let at = |p: DVec3| (turn * (p - origin)).as_vec3();
    let facing = |n: DVec3| (turn * n).as_vec3();
    // Stem cut faces ring about the solid's stored pith axis (`solid_end_grain.rs`); a
    // non-stem solid (or one with no cut token) keeps the round-grain part path.
    let end_frame = paint
        .cut_token
        .and_then(|_| crate::solid_end_grain::EndGrainFrame::new(solid, turn));
    let ring_lines = 1.0 / paint.ring_width_m.max(0.0005);
    let (mut cut, mut natural) = (MeshData::default(), MeshData::default());
    let face_vertex = paint.face.map(|f| move |p: Vec3, n: Vec3| f.vertex(p, n));
    if let Some(whole) = paint.face.and_then(|f| f.whole(solid)) {
        return (
            MeshData::default(),
            cut,
            whole,
            MeshData::default(),
            to_mesh,
        );
    }
    let mut fresh = MeshData::default();
    let cut_vertex = paint.cut_token.map(|token| {
        let frame = &end_frame;
        move |p: Vec3, n: Vec3| {
            if let Some(frame) = frame {
                let (centre, outer_r) = frame.at(f64::from(p.y));
                let heart_r = (outer_r - f64::from(paint.sapwood_m)).max(0.0);
                let c3 = centre.as_vec3();
                #[allow(clippy::cast_possible_truncation)]
                let heart_f = heart_r as f32;
                MeshVertex::end_grain(
                    p.to_array(),
                    n.to_array(),
                    token,
                    [c3.x, c3.z],
                    ring_lines,
                    heart_f,
                    paint.sapwood_m,
                    paint.bark_m,
                )
            } else {
                MeshVertex::plain(p.to_array(), n.to_array()).as_part(token, Grain::Round, None)
            }
        }
    });
    let mut bark_faces: Vec<BarkFace> = Vec::new();
    // Faces two cells share are internal bond faces, never surfaces (`solid_shared`):
    // every stem ring boundary's paired caps vanish here, for every solid.
    let internal = crate::solid_shared::shared_faces(solid);
    // A standing stem's ends (the planes its highest and lowest vertices lie in) carry on as the
    // drawn trunk: not drawn. These are *not* covered by the shared-face rule — a seam cap is
    // exterior to the solid (no second cell shares it; the trunk beyond is drawn separately).
    let open_ends = paint.open_ends.then(|| {
        (solid.cells().iter())
            .flat_map(|c| c.vertices.iter().map(|v| v.z))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| {
                (lo.min(z), hi.max(z))
            })
    });
    let is_open_end = |face: &creeer_sim::solid::ConvexFace| {
        open_ends.is_some_and(|(lo, hi)| {
            let n = face.normal.z;
            n > 0.999 && (face.offset - hi).abs() < 1e-6
                || n < -0.999 && (face.offset + lo).abs() < 1e-6
        })
    };
    for (ci, cell) in solid.cells().iter().enumerate() {
        for (fi, face) in cell.faces.iter().enumerate() {
            if face.ring.len() < 3 || internal[ci][fi] || is_open_end(face) {
                continue;
            }
            let strips = crate::solid_shaved::on_face(&solid.shaved, face);
            if !strips.is_empty() {
                let bark = face.surface == FaceSurface::Bark;
                for piece in crate::solid_shaved::pieces(cell, face, &strips, bark) {
                    let wood = piece.fresh
                        || matches!(face.surface, FaceSurface::CutWood | FaceSurface::Split);
                    let mesh = match (piece.fresh, wood) {
                        (true, _) => &mut fresh,
                        (false, true) => &mut cut,
                        (false, false) => &mut natural,
                    };
                    let ring = piece.ring.iter().map(|p| at(*p));
                    let make = cut_vertex.as_ref().filter(|_| wood);
                    push_flat(mesh, ring, facing(piece.lit(face.normal)), make);
                }
                if !bark {
                    continue;
                }
            }
            match face.surface {
                FaceSurface::Bark => {
                    let mut keys = Vec::with_capacity(face.ring.len());
                    let mut positions = Vec::with_capacity(face.ring.len());
                    for &vi in &face.ring {
                        let p = at(cell.vertices[vi]);
                        positions.push(p);
                        keys.push(key_of(p));
                    }
                    // Area of the (planar, convex) ring: half the fan cross-sum's length.
                    let p0 = cell.vertices[face.ring[0]];
                    let mut cross = DVec3::ZERO;
                    for k in 1..face.ring.len() - 1 {
                        cross += (cell.vertices[face.ring[k]] - p0)
                            .cross(cell.vertices[face.ring[k + 1]] - p0);
                    }
                    bark_faces.push(BarkFace {
                        keys,
                        positions,
                        normal: facing(face.normal),
                        weight: (0.5 * cross.length()).max(1e-9),
                    });
                }
                FaceSurface::CutWood | FaceSurface::Split => {
                    let ring = face.ring.iter().map(|&vi| at(cell.vertices[vi]));
                    if let Some(face_vertex) = &face_vertex {
                        push_flat(&mut natural, ring, facing(face.normal), Some(face_vertex));
                        continue;
                    }
                    push_flat(&mut cut, ring, facing(face.normal), cut_vertex.as_ref());
                    let open = crate::solid_slots::open(solid, cell, face);
                    crate::solid_slots::shade(&mut cut.vertices, &open);
                }
                FaceSurface::Natural | FaceSurface::Flaked => push_flat(
                    &mut natural,
                    face.ring.iter().map(|&vi| at(cell.vertices[vi])),
                    facing(face.normal),
                    face_vertex.as_ref(),
                ),
            }
        }
    }
    // An empty bucket has no indices (a face only ever pushes both), and the caller drops it.
    let bark = bark_mesh(&bark_faces, paint);
    (bark, cut, natural, fresh, to_mesh)
}

/// The same without what an edge has just been over.
#[cfg(test)]
pub(crate) fn solid_to_meshes(
    solid: &SolidBody,
    paint: &SolidPaint,
) -> (MeshData, MeshData, MeshData, DQuat) {
    let (bark, cut, natural, _, to_mesh) = solid_meshes(solid, paint);
    (bark, cut, natural, to_mesh)
}

/// A position's weld key: its canonical coordinates on a 0.1 mm grid, so vertices computed
/// twice (a stem ring shared by the frustums below and above it, a split plane's crossings)
/// are one vertex, while real features (millimetres and up) never merge.
fn key_of(p: Vec3) -> (i32, i32, i32) {
    let q = |v: f32| {
        #[allow(clippy::cast_possible_truncation)] // on the grid: integral by construction
        let on_grid = (f64::from(v) * 10_000.0).round() as i64;
        i32::try_from(on_grid).unwrap_or(i32::MAX)
    };
    (q(p.x), q(p.y), q(p.z))
}

/// One bark vertex at `position` facing `normal`, in the species' bark token if the paint
/// has one (the tree-bark shader, with its micro-bump) or plain otherwise.
fn bark_vertex(paint: &SolidPaint, position: Vec3, normal: Vec3) -> MeshVertex {
    match paint.bark_token {
        Some(token) => {
            let (occlusion, height) = ao_height(paint.height, position.y);
            MeshVertex::tree_bark(
                position.to_array(),
                normal.to_array(),
                token,
                paint.marks_token,
                (occlusion, paint.bark_tone, height, position.y),
            )
        }
        None => MeshVertex::plain(position.to_array(), normal.to_array()),
    }
}

/// The cosine past which two bark faces meeting at a vertex are a crease, not a curve
/// (~65°): a stem's own facets are a tenth of a turn apart (36° at 10 sides) and stay
/// smooth; a splinter's corner or a peel's edge keeps its flat normals.
const CREASE_COS: f32 = 0.42;

/// Welds bark faces into one smooth mesh: vertices at the same place share the area-weighted
/// average of their faces' normals, unless those faces meet in a crease (then each keeps
/// its own flat normal). Cut faces are a separate mesh, so a bark vertex on a notch's edge
/// still ends sharp against the fresh wood.
fn bark_mesh(faces: &[BarkFace], paint: &SolidPaint) -> MeshData {
    let mut mesh = MeshData::default();
    let mut welds: BTreeMap<(i32, i32, i32), Weld> = BTreeMap::new();
    for face in faces {
        for &key in &face.keys {
            let w = welds.entry(key).or_default();
            if w.sum == DVec3::ZERO {
                w.first = face.normal;
            } else if w.first.dot(face.normal) < CREASE_COS {
                w.sharp = true;
            }
            w.sum += DVec3::from(face.normal) * face.weight;
        }
    }
    for face in faces {
        let m = u32::try_from(face.keys.len()).unwrap_or(0);
        let mut slots: Vec<u32> = Vec::with_capacity(face.keys.len());
        for (key, &p) in face.keys.iter().zip(&face.positions) {
            let w = welds.get_mut(key).expect("gathered above");
            let slot = match w.slot {
                Some(slot) if !w.sharp => slot,
                _ => {
                    let normal = if w.sharp {
                        face.normal
                    } else {
                        w.sum.normalize_or(DVec3::from(face.normal)).as_vec3()
                    };
                    let index = mesh.vertices.len();
                    mesh.vertices.push(bark_vertex(paint, p, normal));
                    #[allow(clippy::cast_possible_truncation)] // mesh sizes are small
                    let index = index as u32;
                    if !w.sharp {
                        w.slot = Some(index);
                    }
                    index
                }
            };
            slots.push(slot);
        }
        for k in 1..m.saturating_sub(1) {
            mesh.indices
                .extend_from_slice(&[slots[0], slots[k as usize], slots[k as usize + 1]]);
        }
    }
    mesh
}

/// Pushes one flat-shaded convex ring facing `n` (fan-triangulated) into `mesh`, its vertices
/// made by `make` (`None`: plain vertices).
fn push_flat<F>(mesh: &mut MeshData, ring: impl Iterator<Item = Vec3>, n: Vec3, make: Option<&F>)
where
    F: Fn(Vec3, Vec3) -> MeshVertex,
{
    let Ok(base) = u32::try_from(mesh.vertices.len()) else {
        return;
    };
    mesh.vertices.extend(ring.map(|p| match make {
        Some(make) => make(p, n),
        None => MeshVertex::plain(p.to_array(), n.to_array()),
    }));
    let m = u32::try_from(mesh.vertices.len()).unwrap_or(base) - base;
    for k in 1..m.saturating_sub(1) {
        mesh.indices
            .extend_from_slice(&[base, base + k, base + k + 1]);
    }
}

#[cfg(test)]
#[path = "solid_meshes_tests.rs"]
mod tests;
