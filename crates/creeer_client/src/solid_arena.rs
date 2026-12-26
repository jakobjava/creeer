//! A solid's meshes in the renderer's arena (`solid_view.rs`): put there, replaced in place,
//! freed.

use super::*;

/// One mesh of a rebuild: replaced in its old id, freed if the new mesh is empty, added
/// if the old build had none.
pub(super) fn put_mesh(
    arena: &mut MeshArena,
    old: Option<MeshId>,
    mesh: &MeshData,
) -> Option<MeshId> {
    if mesh.indices.is_empty() {
        if let Some(id) = old {
            arena.remove(id);
        }
        None
    } else {
        Some(match old {
            Some(id) => arena.replace(id, mesh),
            None => arena.add(mesh),
        })
    }
}

/// Frees every mesh a cached solid holds (it left view, or its stem was down).
pub(crate) fn free_cached(arena: &mut MeshArena, cached: &CachedSolid) {
    for id in [
        cached.bark,
        cached.cut,
        cached.natural,
        cached.marks,
        cached.chalk_marks,
        cached.smudges,
        cached.fresh,
    ]
    .into_iter()
    .flatten()
    {
        arena.remove(id);
    }
}
