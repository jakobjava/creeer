//! Meshes read back from the arena (`mesh.rs`), to make others of them.

use super::{MeshArena, MeshData, MeshId};

impl MeshArena {
    /// The coarsest level of mesh `id` as it was registered; none if it has been removed.
    pub fn data(&self, id: MeshId) -> Option<MeshData> {
        let range = &self.ranges[self.meshes[self.live_slot(id)?].first];
        let from = |first: u32, n: u32| first as usize..(first + n) as usize;
        let base = u32::try_from(range.base_vertex).ok()?;
        Some(MeshData {
            vertices: self.vertices[from(base, range.vertex_count)].to_vec(),
            indices: self.indices[from(range.first_index, range.index_count)].to_vec(),
        })
    }
}
