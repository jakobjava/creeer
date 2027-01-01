//! Cuts in standing trunks as they are seen (ADR-0170): the tree is drawn as it grew but for the
//! height its trunk is cut at, and there its own solid is, notch faces and all.

use crate::part_meshes::PartMeshes;
use crate::solid_view::{
    SolidView, build_cached, decode_solid, emit_paint, fnv64, free_cached, standing_paint,
};
use crate::tree_draw::{draw_tree, instance, scale, variant};
use crate::tree_view::{NOTCH_SEEN, TreeView};
use creeer_math::Frame64;
use creeer_math::glam::{DVec3, Vec3};
use creeer_render::{MeshArena, MeshData, MeshId, MeshVertex, Scene};
use creeer_server::client::Connection;
use creeer_sim::solid::clip::{SplitHalf, split_cell};
use creeer_sim::solid::{FaceSurface, SolidBody};
use creeer_sim::trees::spine;

/// So much of the trunk over and under a cut is its solid too (m), and the steps that goes in: the
/// trunk about it is not made again for every blow.
const ABOUT: f64 = 0.02;
const STEP: f64 = 0.02;
/// The tree's own trunk goes so far into that (m), so that no gap is seen between them.
const LAP: f64 = 0.004;

/// A trunk without what is cut: from and to which height (m up the stem), and its mesh.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hole {
    band: (f64, f64),
    /// None while the tree's own meshes are not known.
    mesh: Option<MeshId>,
}

/// From and to which height `solid`, a stem, is cut: what of it is to be seen that is no bark but
/// its ends. All of it, if that is nothing.
fn band(solid: &SolidBody) -> Option<(f64, f64)> {
    let ends = solid.bounds().map(|(lo, hi)| (lo.z, hi.z))?;
    let hidden = crate::solid_shared::shared_faces(solid);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (cell, hidden) in solid.cells().iter().zip(&hidden) {
        for (face, _) in (cell.faces.iter().zip(hidden)).filter(|(f, h)| !**h && seen(f, ends)) {
            for &v in &face.ring {
                lo = lo.min(cell.vertices[v].z);
                hi = hi.max(cell.vertices[v].z);
            }
        }
    }
    if lo > hi {
        return Some(ends);
    }
    let lo = ((lo - ABOUT) / STEP).floor() * STEP;
    let hi = ((hi + ABOUT) / STEP).ceil() * STEP;
    Some((lo.max(ends.0), hi.min(ends.1)))
}

/// Whether `face` is one a cut made: no bark, and not where the stem (from, to which height) ends.
fn seen(face: &creeer_sim::solid::ConvexFace, ends: (f64, f64)) -> bool {
    let end = (face.normal.z > 0.999 && (face.offset - ends.1).abs() < 1e-3)
        || (face.normal.z < -0.999 && (face.offset + ends.0).abs() < 1e-3);
    face.surface != FaceSurface::Bark && !end
}

/// What of `solid` is between the two heights of `band`.
fn between(solid: &SolidBody, band: (f64, f64)) -> SolidBody {
    let cut = FaceSurface::CutWood;
    let cells = (solid.cells().iter())
        .filter_map(|cell| match split_cell(cell, DVec3::Z, band.1, cut).0 {
            SplitHalf::Cell(under) => match split_cell(&under, DVec3::Z, band.0, cut).1 {
                SplitHalf::Cell(c) => Some(c),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let mut part = SolidBody::from_cells(cells, &*solid.material, solid.density, solid.grain);
    part.pith.clone_from(&solid.pith);
    part.grain_origin = solid.grain_origin;
    part.marks.clone_from(&solid.marks);
    part.shaved.clone_from(&solid.shaved);
    part
}

/// `mesh` without what of its trunk, `radius` across its half about `axis` (m, mesh x and z), is
/// between the heights of `band`; the mesh drawn scaled by `scale`.
#[allow(clippy::cast_possible_truncation)] // mesh space
fn without(
    mesh: &MeshData,
    scale: Vec3,
    (lo, hi): (f64, f64),
    (axis, radius): (DVec3, f64),
) -> MeshData {
    let (lo, hi) = ((lo + LAP) as f32 / scale.y, (hi - LAP) as f32 / scale.y);
    let (ax, az) = (axis.x as f32 / scale.x, axis.z as f32 / scale.z);
    let near = 1.6 * radius as f32 / scale.x;
    let mut out = MeshData {
        vertices: mesh.vertices.clone(),
        indices: Vec::with_capacity(mesh.indices.len()),
    };
    for t in mesh.indices.as_chunks::<3>().0 {
        let v = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize]);
        let (low, high) = (v.iter()).fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), v| {
            (l.min(v.position[1]), h.max(v.position[1]))
        });
        let trunk = (v.iter()).all(|v| (v.position[0] - ax).hypot(v.position[2] - az) < near);
        if !trunk || high <= lo || low >= hi {
            out.indices.extend_from_slice(t);
            continue;
        }
        for (at, under) in [(lo, true), (hi, false)] {
            let ring = clipped(&v, at, under);
            let first = u32::try_from(out.vertices.len()).unwrap_or(u32::MAX);
            for k in 1..ring.len().saturating_sub(1) {
                let k = u32::try_from(k).unwrap_or(0);
                out.indices.extend([first, first + k, first + k + 1]);
            }
            out.vertices.extend(ring);
        }
    }
    out
}

/// What of triangle `t` is `under` (or over) height `at`.
fn clipped(t: &[MeshVertex; 3], at: f32, under: bool) -> Vec<MeshVertex> {
    let off = |v: &MeshVertex| (v.position[1] - at) * if under { 1.0 } else { -1.0 };
    let mut ring = Vec::with_capacity(4);
    for k in 0..3 {
        let (a, b) = (&t[k], &t[(k + 1) % 3]);
        let (da, db) = (off(a), off(b));
        if da <= 0.0 {
            ring.push(*a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            let s = da / (da - db);
            let mix = |x: f32, y: f32| x + (y - x) * s;
            let normal = Vec3::from(a.normal).lerp(Vec3::from(b.normal), s);
            ring.push(MeshVertex {
                position: std::array::from_fn(|i| mix(a.position[i], b.position[i])),
                normal: normal.normalize_or(Vec3::from(a.normal)).to_array(),
                grain: std::array::from_fn(|i| mix(a.grain[i], b.grain[i])),
                ..*a
            });
        }
    }
    ring
}

impl SolidView {
    /// Draws the trees near by that are cut into, and the stumps, in their exact leaned frame.
    pub(crate) fn emit_standing_notches(
        &mut self,
        trees: &TreeView,
        parts: &PartMeshes,
        conn: &Connection,
        arena: &mut MeshArena,
        scene: &mut Scene,
    ) {
        let mut live = Vec::new();
        for (&tree_id, cut) in &conn.trees {
            if cut.solid.is_empty() {
                continue;
            }
            let Some((standing, forest)) = trees.standing(tree_id) else {
                continue;
            };
            if !cut.down && (standing.base - trees.eye()).length() >= NOTCH_SEEN {
                continue;
            }
            live.push(tree_id);
            let species = &forest.species[usize::from(standing.species)];
            let tree = instance(&standing, species);
            // Staleness by byte equality against cached spec (memcmp, m14(c)).
            let stale = self
                .standing_specs
                .get(&tree_id)
                .is_none_or(|s| s.as_slice() != cut.solid.as_slice());
            if stale && let Some(mut solid) = decode_solid(&cut.solid) {
                let h = fnv64(&cut.solid);
                let mut paint = standing_paint(species, &standing, &solid);
                if cut.down {
                    paint.open_ends = false;
                    self.forget_hole(tree_id, arena);
                } else if let Some(band) = band(&solid) {
                    solid = between(&solid, band);
                    self.make_hole(tree_id, band, &solid, (parts, &tree), arena);
                }
                let old = self.standing.get(&tree_id);
                let cached = build_cached(solid, paint, h, arena, old);
                self.standing_specs.insert(tree_id, cut.solid.clone());
                self.standing.insert(tree_id, cached);
            }
            if !cut.down {
                let wood = self.holes.get(&tree_id).and_then(|h| h.mesh);
                draw_tree(scene, parts, DVec3::ZERO, &tree, wood);
            }
            let Some(cached) = self.standing.get(&tree_id) else {
                continue;
            };
            let turn =
                spine::leaned_stem_turn(standing.turn, standing.seed, species.form.trunk_curve);
            let frame = Frame64::new(
                standing.base + turn * cached.to_mesh_offset,
                turn * cached.to_mesh,
            );
            emit_paint(cached, frame, None, scene);
        }
        let dead: Vec<u64> = (self.standing.keys())
            .filter(|id| !live.contains(id))
            .copied()
            .collect();
        for id in dead {
            self.standing_specs.remove(&id);
            self.forget_hole(id, arena);
            if let Some(cached) = self.standing.remove(&id) {
                free_cached(arena, &cached);
            }
        }
    }

    /// The trunk of tree `id` (its meshes, its instance) made without what of it `part`, its solid
    /// between the heights of `band`, is.
    fn make_hole(
        &mut self,
        id: u64,
        band: (f64, f64),
        part: &SolidBody,
        (parts, tree): (&PartMeshes, &crate::tree_draw::TreeInstance),
        arena: &mut MeshArena,
    ) {
        let old = self.holes.get(&id).copied();
        if old.is_some_and(|h| h.band == band && h.mesh.is_some()) {
            return;
        }
        let mesh = variant(parts, tree)
            .and_then(|var| Some((arena.data(var.wood[0])?, scale(var, tree))))
            .zip(part.bounds())
            .map(|((wood, scale), (lo, hi))| {
                // (The tree frame, +z up, as the mesh has it, +y up: `tree_draw.rs`.)
                let mid = 0.5 * (lo + hi);
                let axis = DVec3::new(mid.x, mid.z, -mid.y);
                let radius = 0.5 * (hi - lo).truncate().max_element();
                without(&wood, scale, band, (axis, radius))
            })
            .map(|mesh| match old.and_then(|h| h.mesh) {
                Some(id) => arena.replace(id, &mesh),
                None => arena.add(&mesh),
            });
        self.holes.insert(id, Hole { band, mesh });
    }

    /// Drops it.
    fn forget_hole(&mut self, id: u64, arena: &mut MeshArena) {
        if let Some(mesh) = self.holes.remove(&id).and_then(|h| h.mesh) {
            arena.remove(mesh);
        }
    }
}
