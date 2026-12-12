//! Triangle meshes: procedural primitives and the GPU mesh arena.
//!
//! Winding convention: counter-clockwise triangles face outwards (wgpu's default front face),
//! so back faces can be culled.

pub use crate::primitives::Round;
pub use crate::vertex::{MeshVertex, NO_TOKEN};
use creeer_math::glam::Vec3;

/// CPU-side mesh.
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    /// Vertices.
    pub vertices: Vec<MeshVertex>,
    /// Triangle list (counter-clockwise = front).
    pub indices: Vec<u32>,
}

impl MeshData {
    fn push_vertex(&mut self, position: Vec3, normal: Vec3) -> u32 {
        let index = u32::try_from(self.vertices.len()).expect("mesh too large");
        self.vertices
            .push(MeshVertex::plain(position.to_array(), normal.to_array()));
        index
    }

    /// A model read from the packs, its tokens indices into the palette the renderer holds.
    pub fn from_model(model: &creeer_art::model::Model) -> Self {
        Self {
            vertices: model.vertices.iter().map(MeshVertex::from_model).collect(),
            indices: model.indices.clone(),
        }
    }

    /// Adds a planar quad with corners in counter-clockwise order as seen from the front.
    fn push_quad(&mut self, corners: [Vec3; 4], normal: Vec3) {
        let [a, b, c, d] = corners.map(|p| self.push_vertex(p, normal));
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Axis-aligned box centred on the origin with flat-shaded faces.
    pub fn cuboid(half_extents: Vec3) -> Self {
        let h = half_extents;
        let mut mesh = Self::default();
        // For each face: outward normal and two in-plane axes (u × v = normal).
        for (normal, u, v) in [
            (Vec3::X, Vec3::NEG_Z, Vec3::Y),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::X, Vec3::NEG_Z),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        ] {
            let center = normal * h;
            let (du, dv) = (u * h, v * h);
            mesh.push_quad(
                [
                    center - du - dv,
                    center + du - dv,
                    center + du + dv,
                    center - du + dv,
                ],
                normal,
            );
        }
        mesh
    }

    /// Sphere with smooth normals, built from `segments` around and `rings` from pole to pole.
    pub fn uv_sphere(radius: f32, segments: u32, rings: u32) -> Self {
        let (segments, rings) = (segments.max(3), rings.max(2));
        let mut mesh = Self::default();
        for ring in 0..=rings {
            let theta = std::f32::consts::PI * ratio(ring, rings);
            for segment in 0..=segments {
                let phi = std::f32::consts::TAU * ratio(segment, segments);
                let normal = Vec3::new(
                    theta.sin() * phi.cos(),
                    theta.cos(),
                    -theta.sin() * phi.sin(),
                );
                mesh.push_vertex(normal * radius, normal);
            }
        }
        let stride = segments + 1;
        for ring in 0..rings {
            for segment in 0..segments {
                let a = ring * stride + segment;
                let (b, c, d) = (a + stride, a + stride + 1, a + 1);
                if ring != 0 {
                    mesh.indices.extend_from_slice(&[a, b, d]);
                }
                if ring != rings - 1 {
                    mesh.indices.extend_from_slice(&[d, b, c]);
                }
            }
        }
        mesh
    }

    /// Cylinder along +Y centred on the origin, smooth sides and flat caps.
    pub fn cylinder(radius: f32, half_height: f32, segments: u32) -> Self {
        let segments = segments.max(3);
        let mut mesh = Self::default();
        let point = |i: u32| {
            let phi = std::f32::consts::TAU * ratio(i, segments);
            Vec3::new(phi.cos(), 0.0, -phi.sin())
        };
        for i in 0..segments {
            let (n0, n1) = (point(i), point(i + 1));
            let (p0, p1) = (n0 * radius, n1 * radius);
            let up = Vec3::Y * half_height;
            // Side: two smooth-shaded triangles.
            let a = mesh.push_vertex(p0 - up, n0);
            let b = mesh.push_vertex(p1 - up, n1);
            let c = mesh.push_vertex(p1 + up, n1);
            let d = mesh.push_vertex(p0 + up, n0);
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
            // Caps: one triangle each from the centre.
            let top = [up, p0 + up, p1 + up].map(|p| mesh.push_vertex(p, Vec3::Y));
            mesh.indices.extend_from_slice(&top);
            let bottom = [-up, p1 - up, p0 - up].map(|p| mesh.push_vertex(p, Vec3::NEG_Y));
            mesh.indices.extend_from_slice(&bottom);
        }
        mesh
    }

    /// Radius of the smallest origin-centred sphere containing the mesh (for culling).
    pub fn bounding_radius(&self) -> f32 {
        self.vertices
            .iter()
            .map(|v| Vec3::from(v.position).length())
            .fold(0.0, f32::max)
    }
}

fn ratio(i: u32, n: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // small mesh resolutions
    let r = i as f32 / n as f32;
    r
}

/// Handle to a mesh registered in a [`MeshArena`]: its slot and registration generation,
/// so a stale id (slot reused) is ignored by `remove`/`replace`, not freeing the tenant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId {
    pub(crate) slot: u32,
    pub(crate) generation: u32,
}

/// Where one mesh lives inside the shared buffers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MeshRange {
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: i32,
    pub vertex_count: u32, // vertices held in the shared buffer (0 once reclaimed)
    /// Freed by `MeshArena::remove`/`replace` and awaiting compaction: never drawn.
    pub dead: bool,
    pub bounding_radius: f32,
    /// A model's (its vertices name palette tokens): drawn with the full surface.
    pub model: bool,
    /// Uses fragment discard (botanical foliage cutout and/or Bayer dithered LOD transitions).
    pub cutout: bool,
    /// Drawn double-sided (`cull_mode: None`), e.g. botanical leaf-spray cards.
    pub two_sided: bool,
    /// For a level of detail, its silhouette error as a share of the shape's radius.
    pub error: f32,
}

/// One registered mesh: its levels of detail among the arena's ranges, coarsest first.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Levels {
    pub first: usize,
    pub count: usize,
    /// How its error is measured, when it has levels.
    pub round: Option<Round>,
    /// Registration generation of this slot (see [`MeshId`]).
    pub generation: u32,
}

/// All meshes in one vertex and one index buffer (ADR-0003).
#[derive(Debug, Default)]
pub struct MeshArena {
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
    pub(crate) ranges: Vec<MeshRange>,
    pub(crate) meshes: Vec<Levels>,
    /// Freed mesh slots, reused by the next registration (removing a mesh must not grow
    /// the arena forever: a solid rebuilt on every blow used to orphan three meshes a blow).
    free: Vec<u32>,
    /// Live meshes (`len`).
    live: usize,
    /// Vertices awaiting compaction (dead ranges still in the buffers).
    dead_vertices: usize,
    dirty: bool,
}

impl MeshArena {
    /// Registers a mesh; it is uploaded before the next frame.
    pub fn add(&mut self, mesh: &MeshData) -> MeshId {
        let first = self.push_range(mesh, 0.0);
        self.register(Levels {
            first,
            count: 1,
            round: None,
            generation: 0,
        })
    }

    /// Registers a round shape's levels of detail, coarsest first, each with its silhouette
    /// error as a share of its radius (`crate::primitives`). Each instance is drawn with the
    /// coarsest whose error projects under half a pixel.
    pub fn add_levels(&mut self, levels: &[(MeshData, f32)], round: Round) -> MeshId {
        assert!(!levels.is_empty(), "a mesh has at least one level");
        let first = self.ranges.len();
        for (mesh, error) in levels {
            self.push_range(mesh, *error);
        }
        self.register(Levels {
            first,
            count: levels.len(),
            round: Some(round),
            generation: 0,
        })
    }

    fn push_range(&mut self, mesh: &MeshData, error: f32) -> usize {
        let mut cutout = false;
        let mut two_sided = false;
        for v in &mesh.vertices {
            let g = ((v.detail >> 8) & 0xff) as u8;
            if crate::vertex::Grain::is_tree_cutout(g) {
                cutout = true;
                if crate::vertex::Grain::is_leaf_card(g) {
                    two_sided = true;
                }
                if two_sided {
                    break;
                }
            }
        }
        self.ranges.push(MeshRange {
            first_index: u32::try_from(self.indices.len()).expect("arena too large"),
            index_count: u32::try_from(mesh.indices.len()).expect("mesh too large"),
            base_vertex: i32::try_from(self.vertices.len()).expect("arena too large"),
            vertex_count: u32::try_from(mesh.vertices.len()).expect("mesh too large"),
            dead: false,
            bounding_radius: mesh.bounding_radius(),
            model: mesh
                .vertices
                .iter()
                .any(|v| v.material & 0xffff != u32::from(NO_TOKEN)),
            cutout,
            two_sided,
            error,
        });
        self.vertices.extend_from_slice(&mesh.vertices);
        self.indices.extend_from_slice(&mesh.indices);
        self.dirty = true;
        self.ranges.len() - 1
    }

    fn register(&mut self, mut levels: Levels) -> MeshId {
        self.live += 1;
        if let Some(slot) = self.free.pop() {
            // The slot's next tenant: a new generation, so the old tenant's id goes stale.
            levels.generation = self.meshes[slot as usize].generation.wrapping_add(1);
            self.meshes[slot as usize] = levels;
            return MeshId {
                slot,
                generation: levels.generation,
            };
        }
        self.meshes.push(levels);
        MeshId {
            slot: u32::try_from(self.meshes.len() - 1).expect("too many meshes"),
            generation: levels.generation,
        }
    }

    /// Replaces the mesh behind `id`, keeping the id (a solid rebuilt on every cut): the
    /// old ranges are freed for compaction instead of orphaned. A freed/stale id registers afresh.
    pub fn replace(&mut self, id: MeshId, mesh: &MeshData) -> MeshId {
        let Some(slot) = self.live_slot(id) else {
            return self.add(mesh);
        };
        let generation = self.meshes[slot].generation;
        self.tombstone(slot);
        let first = self.push_range(mesh, 0.0);
        self.meshes[slot] = Levels {
            first,
            count: 1,
            round: None,
            generation,
        };
        self.maybe_compact();
        id
    }

    /// Frees `id`'s mesh: ranges stop drawing at once, slot reused by the next registration,
    /// buffer space reclaimed by compaction. Removing a freed/stale id is a no-op.
    pub fn remove(&mut self, id: MeshId) {
        let Some(slot) = self.live_slot(id) else {
            return;
        };
        self.tombstone(slot);
        self.live -= 1;
        self.free.push(id.slot);
        self.dirty = true;
        self.maybe_compact();
    }

    /// `id`'s slot, if the id is that slot's current live tenant (not freed, not stale).
    fn live_slot(&self, id: MeshId) -> Option<usize> {
        let slot = id.slot as usize;
        let levels = self.meshes.get(slot)?;
        (levels.count > 0 && levels.generation == id.generation).then_some(slot)
    }

    /// Marks mesh `slot`'s ranges dead (drawn no more), keeping its slot for reuse.
    fn tombstone(&mut self, slot: usize) {
        let levels = self.meshes[slot];
        for range in self.ranges[levels.first..levels.first + levels.count].iter_mut() {
            self.dead_vertices += range.vertex_count as usize;
            range.index_count = 0;
            range.dead = true;
        }
        self.meshes[slot].count = 0;
        self.dirty = true;
    }

    /// Reclaims dead ranges once they outweigh the live meshes: buffers rebuilt without
    /// them, live offsets remapped in place — ids and levels are untouched.
    fn maybe_compact(&mut self) {
        const WORTH_IT: usize = 8192;
        if self.dead_vertices >= WORTH_IT && self.dead_vertices * 2 > self.vertices.len() {
            self.compact();
        }
    }

    fn compact(&mut self) {
        let mut vertices = Vec::with_capacity(self.vertices.len() - self.dead_vertices);
        let mut indices = Vec::with_capacity(self.indices.len());
        // Ranges shrink too: live ranges renumbered, every mesh's `first` remapped, so
        // tombstones do not accumulate (rescans stay proportional to live, not history).
        let mut ranges = Vec::with_capacity(self.ranges.len());
        let mut remap: Vec<Option<usize>> = Vec::with_capacity(self.ranges.len());
        for range in &self.ranges {
            if range.dead {
                remap.push(None);
                continue;
            }
            let (base, first) = (range.base_vertex as usize, range.first_index as usize);
            let (vc, ic) = (range.vertex_count as usize, range.index_count as usize);
            let mut live = *range;
            live.first_index = u32::try_from(indices.len()).expect("arena too large");
            live.base_vertex = i32::try_from(vertices.len()).expect("arena too large");
            vertices.extend_from_slice(&self.vertices[base..base + vc]);
            indices.extend_from_slice(&self.indices[first..first + ic]);
            remap.push(Some(ranges.len()));
            ranges.push(live);
        }
        for levels in &mut self.meshes {
            if levels.count > 0 {
                levels.first = remap[levels.first].expect("a live mesh's first range lives");
            } else {
                levels.first = 0;
            }
        }
        self.ranges = ranges;
        self.vertices = vertices;
        self.indices = indices;
        self.dead_vertices = 0;
        self.dirty = true;
    }

    /// Number of live meshes registered.
    pub fn len(&self) -> usize {
        self.live
    }

    /// True if no mesh is live.
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Returns the data to upload if it changed since the last call.
    pub(crate) fn take_upload(&mut self) -> Option<(&[MeshVertex], &[u32])> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        Some((&self.vertices, &self.indices))
    }
}

#[cfg(test)]
#[path = "mesh_tests.rs"]
mod tests;
