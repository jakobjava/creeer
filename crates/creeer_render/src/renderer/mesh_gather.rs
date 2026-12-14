//! A frame's instances gathered into the mesh pass's lists (`mesh_pass.rs`): culled for the
//! camera and for each shadow cascade, and a mesh with levels of detail drawn at each
//! instance's level, on screen and in each cascade (`levels.rs`).

use super::*;
use crate::mesh::Levels;
use creeer_math::glam::{Quat, Vec3};

/// One draw call: a mesh's range in the arena (one of its levels) and a range of the instance
/// buffer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draw {
    pub range: usize,
    pub first_instance: u32,
    pub instance_count: u32,
    /// True when a single-sided cutout mesh (e.g. tree wood) has `fade >= 0.995` and can use
    /// the zero-discard opaque shadow, prepass, and Early-Z scene pipelines.
    pub solid: bool,
}

const MESH_VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 6 => Uint32, 8 => Uint32, 9 => Float32x2];
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x3, 7 => Uint32, 5 => Float32x4];

/// Vertex buffer layouts shared by every pipeline that draws instanced meshes.
pub(crate) fn instanced_vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<MeshVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &MESH_VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ]
}

/// The buffers needed to issue instanced draws.
pub(crate) struct MeshBuffers<'a> {
    pub vertices: &'a wgpu::Buffer,
    pub indices: &'a wgpu::Buffer,
    pub instances: &'a wgpu::Buffer,
}

impl MeshBuffers<'_> {
    /// Binds the buffers and issues `draws` (pipeline and bind groups are set by the caller).
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, meshes: &MeshArena, draws: &[Draw]) {
        if draws.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, self.instances.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for draw in draws {
            let range = meshes.ranges[draw.range];
            pass.draw_indexed(
                range.first_index..range.first_index + range.index_count,
                range.base_vertex,
                draw.first_instance..draw.first_instance + draw.instance_count,
            );
        }
    }
}

pub(in crate::renderer) fn create_instance_buffer(
    device: &wgpu::Device,
    capacity: usize,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (capacity * std::mem::size_of::<InstanceRaw>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The most levels of detail a mesh may have (defined with the arena, which refuses more).
pub(super) use crate::mesh::MAX_LEVELS;

/// The cull bound's radius (mesh space): the largest bounding radius over every level, so
/// no level's tip is culled while another level's would be seen (LAWS 4: no pops).
pub(crate) fn lod_cull_bound(ranges: &[crate::mesh::MeshRange]) -> f32 {
    ranges
        .iter()
        .map(|range| range.bounding_radius)
        .fold(0.0, f32::max)
}

/// What instances are culled against, and their levels chosen for, this frame.
pub(super) struct Cull<'a> {
    pub camera: DVec3,
    pub frustum: Frustum,
    pub shadows: Option<(&'a [Cascade; CASCADES], &'a LightBasis)>,
    /// The viewport's height in pixels over 2·tan(fov/2).
    pub focal: f32,
}

impl MeshPass {
    /// Gathers `batch`, the instances of the mesh registered as `levels`, into the passes'
    /// lists, recording their draws in `pass_draws` (each pass's own). Each instance is
    /// converted once, and lands in each pass it reaches at its level there.
    pub(super) fn gather_mesh(
        &mut self,
        pass_draws: &mut [Vec<Draw>],
        meshes: &MeshArena,
        levels: Levels,
        batch: &[Instance],
        cull: &Cull<'_>,
        stats: &mut RenderStats,
    ) {
        assert!(levels.count <= MAX_LEVELS, "too many levels of detail");
        // A removed mesh (tombstoned: no ranges) with instances still pending draws
        // nothing; indexing ranges[0] here used to panic on its first instance.
        if levels.count == 0 {
            return;
        }
        let ranges = &meshes.ranges[levels.first..levels.first + levels.count];
        let split_fade = levels.count == 1 && ranges[0].cutout && !ranges[0].two_sided;
        let bucket_count = if split_fade { 2 } else { levels.count };
        // Each pass and level's instances, in `self.buckets[pass * MAX_LEVELS + level]`.
        for instance in batch {
            let raw = InstanceRaw::new(instance, cull.camera);
            let center = Vec3::from(raw.position);
            let bound = lod_cull_bound(ranges) * instance.scale.max_element();
            let fade_slot = usize::from(split_fade && raw.color[1] < 0.995);
            if cull.frustum.intersects_sphere(center, bound) {
                // On screen: the coarsest level under half a pixel.
                let k = if split_fade {
                    fade_slot
                } else {
                    levels.round.map_or(0, |round| {
                        let rotation = Quat::from_array(raw.rotation);
                        levels::level(ranges, round, center, rotation, instance.scale, cull.focal)
                    })
                };
                self.buckets[k].push(raw);
            } else {
                stats.instances_culled += 1;
            }
            if let Some((cascades, basis)) = cull.shadows {
                let radius = levels
                    .round
                    .map_or(0.0, |round| levels::round_radius(round, instance.scale));
                let skip_far_foliage = ranges[0].cutout && ranges[0].two_sided;
                for (c, cascade) in cascades.iter().enumerate() {
                    if skip_far_foliage && c + 1 == CASCADES {
                        continue;
                    }
                    if cascade.may_cast_into(basis, center, bound) {
                        // In a cascade: the coarsest level under half a texel of its map.
                        let k = if split_fade {
                            fade_slot
                        } else if levels.round.is_some() {
                            levels::shadow_level(ranges, radius, cascade.texel)
                        } else {
                            0
                        };
                        self.buckets[(1 + c) * MAX_LEVELS + k].push(raw);
                    }
                }
            }
        }
        for (p, list) in self.pass_scratch.iter_mut().enumerate() {
            for k in 0..bucket_count {
                let bucket = &mut self.buckets[p * MAX_LEVELS + k];
                if bucket.is_empty() {
                    continue;
                }
                let range = if split_fade {
                    levels.first
                } else {
                    levels.first + k
                };
                pass_draws[p].push(Draw {
                    range,
                    first_instance: u32::try_from(list.len()).expect("instance count"),
                    instance_count: u32::try_from(bucket.len()).expect("instance count"),
                    solid: split_fade && k == 0,
                });
                list.append(bucket);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::MeshRange;

    fn range(bounding_radius: f32) -> MeshRange {
        MeshRange {
            first_index: 0,
            index_count: 0,
            base_vertex: 0,
            vertex_count: 0,
            dead: false,
            bounding_radius,
            model: false,
            cutout: false,
            two_sided: false,
            error: 0.0,
        }
    }

    /// The cull bound must cover every level of detail, not only the coarsest: a finer
    /// level's tip inside the frustum (or a cascade) must not pop out at the edge.
    #[test]
    fn lod_cull_bound_covers_every_level() {
        // Foliage tiers (audit m1, recomputed from the builders): the 32-segment tier's
        // bounding radius 0.6905 exceeds the first level's 0.6774.
        let foliage = [range(0.6774), range(0.6905)];
        assert!(
            lod_cull_bound(&foliage) >= 0.6905,
            "bound {} < 0.6905",
            lod_cull_bound(&foliage)
        );
        // Sacks: 0.6547 over the first level's 0.6458.
        let sacks = [range(0.6458), range(0.6547)];
        assert!(lod_cull_bound(&sacks) >= 0.6547);
        // One level: its own radius, as before.
        assert_eq!(lod_cull_bound(&foliage[..1]), 0.6774);
    }
}
