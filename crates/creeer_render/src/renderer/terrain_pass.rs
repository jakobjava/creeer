//! Terrain chunks: GPU storage, culling and drawing (camera view and shadow cascades).
//!
//! Each chunk has its own vertex and index buffer (chunks come and go as the camera moves);
//! one per-frame instance buffer holds the camera-relative origin of every chunk drawn, first
//! for the camera, then for each shadow cascade.

use super::*;
use crate::shadow::LightBasis;
use crate::terrain::{GroundUniform, TerrainMeshData, TerrainVertex, pattern_offset};
use creeer_math::glam::{DVec3, Vec3};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Snorm8x4, 2 => Unorm8x4, 3 => Snorm8x4, 4 => Float32, 8 => Unorm8x4
];
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4];
/// Bytes per instance: camera-relative origin (xyz) with the chunk's size (w, for the blend
/// towards the coarser level), the body's rotation, and where the chunk's origin lies in the
/// ground's pattern (xyz, `terrain::PATTERN_PERIOD`).
const INSTANCE_SIZE: u64 = 48;
/// Floats per instance.
const INSTANCE_FLOATS: usize = 12;
/// Cascades whose texels are this wide (m) or wider draw no caps (`TerrainPass::prepare`).
const CAP_TEXEL: f32 = 0.04;

fn vertex_layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TerrainVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: INSTANCE_SIZE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ]
}

/// One uploaded chunk.
struct GpuChunk {
    origin: DVec3,
    /// Its origin within the ground's pattern ([`pattern_offset`]).
    pattern: [f32; 3],
    /// Index of the body frame it is drawn in.
    frame: u16,
    /// Edge length (m), for blending towards the coarser level (0: none).
    size: f32,
    center: Vec3,
    radius: f32,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Indices of the surface; then the caps of each face (start, end).
    surface: u32,
    caps: [(u32, u32); 6],
}

/// Terrain chunks and the pipelines that draw them.
pub(super) struct TerrainPass {
    /// Drawn alone, and after the depth prepass (ambient occlusion on).
    pipeline: [wgpu::RenderPipeline; 2],
    /// Depth only, for the prepass.
    prepass: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    chunks: HashMap<u64, GpuChunk>,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    /// (chunk, instance, cap faces) drawn for the camera, then per cascade.
    draws: Vec<(u64, u32, u8)>,
    shadow_draws: [Vec<(u64, u32, u8)>; CASCADES],
    /// Triangles drawn for the camera in the last frame.
    pub(super) triangles: usize,
    /// The ground's layers, as the globals carry them to the shader.
    pub(super) layers: GroundUniform,
    /// The decoratives on the ground, drawn with it.
    pub(super) cover: super::cover_pass::CoverPass,
}

impl TerrainPass {
    pub(super) fn new(
        device: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        shadow_sample_layout: &wgpu::BindGroupLayout,
        luts_layout: &wgpu::BindGroupLayout,
        cascade_layout: &wgpu::BindGroupLayout,
        ao_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let source = concat!(
            include_str!("../shaders/ao_sample.wgsl"),
            "\n",
            include_str!("../shaders/atmosphere.wgsl"),
            "\n",
            include_str!("../shaders/lighting.wgsl"),
            "\n",
            include_str!("../shaders/ground.wgsl"),
            "\n",
            include_str!("../shaders/terrain.wgsl")
        );
        let module = shader(device, "terrain", source);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain"),
            bind_group_layouts: &[
                Some(globals_layout),
                Some(shadow_sample_layout),
                Some(luts_layout),
                Some(ao_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = |depth_stencil| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("terrain"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &vertex_layouts(),
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil,
                multisample: scene_multisample(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(HDR_FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let shadow_module = shader(
            device,
            "terrain shadow",
            include_str!("../shaders/terrain_shadow.wgsl"),
        );
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain shadow"),
            bind_group_layouts: &[Some(globals_layout), Some(cascade_layout)],
            immediate_size: 0,
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain shadow"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shadow_module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &vertex_layouts(),
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(super::shadow_pass::shadow_depth_state()),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let prepass = prepass_pipeline(
            device,
            "terrain prepass",
            globals_layout,
            &module,
            "vs_main",
            &vertex_layouts(),
            Some(wgpu::Face::Back),
        );
        Self {
            pipeline: [scene_depth_state(), after_prepass_depth_state()].map(pipeline),
            prepass,
            shadow_pipeline,
            chunks: HashMap::new(),
            instances: instance_buffer(device, 256),
            instance_capacity: 256,
            draws: Vec::new(),
            shadow_draws: Default::default(),
            triangles: 0,
            layers: GroundUniform::of(&[]),
            cover: super::cover_pass::CoverPass::new(
                device,
                [globals_layout, shadow_sample_layout, luts_layout, ao_layout],
            ),
        }
    }

    pub(super) fn insert(
        &mut self,
        device: &wgpu::Device,
        id: u64,
        frame: u16,
        origin: DVec3,
        mesh: &TerrainMeshData,
    ) {
        if mesh.indices.is_empty() {
            self.chunks.remove(&id);
            return;
        }
        let (center, radius) = mesh.bounds();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terrain vertices"),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terrain indices"),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let surface = mesh
            .surface_indices
            .min(u32::try_from(mesh.indices.len()).expect("chunk mesh too large"));
        self.chunks.insert(
            id,
            GpuChunk {
                origin,
                pattern: pattern_offset(origin),
                frame,
                size: mesh.chunk_size,
                center,
                radius,
                vertices,
                indices,
                surface,
                caps: mesh.caps,
            },
        );
    }

    pub(super) fn remove(&mut self, id: u64) {
        self.chunks.remove(&id);
    }

    pub(super) fn len(&self) -> usize {
        self.chunks.len()
    }

    /// Chunks drawn for the camera in the last frame.
    pub(super) fn drawn(&self) -> usize {
        self.draws.len()
    }

    /// The draws recorded for the last frame's terrain: each chunk's surface and caps, for the
    /// camera (twice with the depth prepass) and into each cascade.
    pub(super) fn draw_count(&self, prepassed: bool) -> usize {
        let count = |draws: &[(u64, u32, u8)]| -> usize {
            (draws.iter())
                .map(|&(id, _, caps)| {
                    let chunk = &self.chunks[&id];
                    let drawn =
                        |f: &usize| caps & (1 << f) != 0 && chunk.caps[*f].1 > chunk.caps[*f].0;
                    1 + (0..6).filter(drawn).count()
                })
                .sum()
        };
        let camera = count(&self.draws) * if prepassed { 2 } else { 1 };
        camera + self.shadow_draws.iter().map(|d| count(d)).sum::<usize>()
    }

    /// Culls the chunks `ids` against the camera and the cascades and uploads the instances.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ids: &[(u64, u8)],
        frames: &[crate::TerrainFrame],
        camera: DVec3,
        frustum: &Frustum,
        shadows: Option<(&[Cascade; CASCADES], &LightBasis)>,
    ) {
        let mut origins: Vec<[f32; INSTANCE_FLOATS]> = Vec::new();
        self.draws.clear();
        for draws in &mut self.shadow_draws {
            draws.clear();
        }
        self.triangles = 0;
        let mut per_cascade: [Vec<(u64, u8, [f32; INSTANCE_FLOATS])>; CASCADES] =
            Default::default();
        for &(id, caps) in ids {
            let Some(chunk) = self.chunks.get(&id) else {
                continue;
            };
            let body = frames
                .get(usize::from(chunk.frame))
                .copied()
                .unwrap_or(crate::TerrainFrame::IDENTITY);
            let rotation = body.rotation.as_quat();
            let origin = (body.rotation * chunk.origin + body.position - camera).as_vec3();
            let center = origin + rotation * chunk.center;
            let mut instance_data = [0.0f32; INSTANCE_FLOATS];
            instance_data[..3].copy_from_slice(&origin.to_array());
            instance_data[3] = chunk.size;
            instance_data[4..8].copy_from_slice(&rotation.to_array());
            instance_data[8..11].copy_from_slice(&chunk.pattern);
            if frustum.intersects_sphere(center, chunk.radius) {
                let instance = u32::try_from(origins.len()).expect("instance count");
                origins.push(instance_data);
                self.draws.push((id, instance, caps));
                self.triangles += chunk.surface as usize / 3;
            }
            // Only chunks within the shadow range cast: a coarse chunk far away overlaps every
            // cascade sideways, but cannot shade the few hundred metres they cover.
            if let Some((cascades, basis)) = shadows
                && center.length() - chunk.radius < cascades[CASCADES - 1].far
            {
                for (c, cascade) in cascades.iter().enumerate() {
                    if cascade.may_cast_into(basis, center, chunk.radius) {
                        // A cap closes a sliver a few cm wide at most: wider texels cannot let
                        // light through it (one of the filter's 49 texels; G2.11 L2).
                        let caps = if cascade.texel < CAP_TEXEL { caps } else { 0 };
                        per_cascade[c].push((id, caps, instance_data));
                    }
                }
            }
        }
        for (c, list) in per_cascade.into_iter().enumerate() {
            for (id, caps, origin) in list {
                let instance = u32::try_from(origins.len()).expect("instance count");
                origins.push(origin);
                self.shadow_draws[c].push((id, instance, caps));
            }
        }
        if origins.len() > self.instance_capacity {
            self.instance_capacity = origins.len().next_power_of_two();
            self.instances = instance_buffer(device, self.instance_capacity);
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&origins));
    }

    fn issue(&self, pass: &mut wgpu::RenderPass<'_>, draws: &[(u64, u32, u8)]) {
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for &(id, instance, caps) in draws {
            let chunk = &self.chunks[&id];
            pass.set_vertex_buffer(0, chunk.vertices.slice(..));
            pass.set_index_buffer(chunk.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..chunk.surface, 0, instance..instance + 1);
            for (face, &(start, end)) in chunk.caps.iter().enumerate() {
                if caps & (1 << face) != 0 && end > start {
                    pass.draw_indexed(start..end, 0, instance..instance + 1);
                }
            }
        }
    }

    /// Draws the chunks into the scene pass (globals bound at group 0).
    pub(super) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        shadow_sampling: &wgpu::BindGroup,
        luts: &wgpu::BindGroup,
        ao: &wgpu::BindGroup,
        prepassed: bool,
    ) {
        if !self.draws.is_empty() {
            pass.set_pipeline(&self.pipeline[usize::from(prepassed)]);
            pass.set_bind_group(1, shadow_sampling, &[]);
            pass.set_bind_group(2, luts, &[]);
            pass.set_bind_group(3, ao, &[]);
            self.issue(pass, &self.draws);
        }
        (self.cover).draw(pass, [shadow_sampling, luts, ao], prepassed);
    }

    /// Draws the camera's chunks into the depth prepass (globals bound by the caller).
    pub(super) fn draw_prepass(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.draws.is_empty() {
            pass.set_pipeline(&self.prepass);
            self.issue(pass, &self.draws);
        }
        self.cover.draw_prepass(pass);
    }

    /// Draws the shadow casters of one cascade (globals and cascade bound by the caller).
    pub(super) fn draw_shadows(&self, pass: &mut wgpu::RenderPass<'_>, cascade: usize) {
        if self.shadow_draws[cascade].is_empty() {
            return;
        }
        pass.set_pipeline(&self.shadow_pipeline);
        self.issue(pass, &self.shadow_draws[cascade]);
    }
}

fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("terrain instances"),
        size: capacity as u64 * INSTANCE_SIZE,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
