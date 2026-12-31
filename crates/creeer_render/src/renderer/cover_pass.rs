//! Decoratives on the ground (G2.11, ADR-0040; `cover.rs`, `cover.wgsl`): one instanced draw a
//! shape, in the depth prepass (so they take ambient occlusion and give the ground their contact
//! shadows) and in the scene pass, drawn with the terrain. The client hands the instances over
//! each frame, camera-relative and already culled (`Renderer::set_cover`).

use super::*;
use crate::cover::{CoverInstance, CoverVertex, SHAPES, shapes};
use wgpu::util::DeviceExt;

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32];
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    3 => Float32x3, 4 => Float32x2, 5 => Snorm8x4, 6 => Unorm8x4, 7 => Float32
];

fn layouts() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CoverVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CoverInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ]
}

/// Which shapes (in `CoverShape`'s order) are whole enough for the depth prepass, and so take
/// and give the screen's occlusion and contact shadows. Grass blades and fern leaflets are finer
/// than those can see: they peppered the ground about them with black dots (ADR-0169).
const WHOLE: [bool; SHAPES] = [false, true, false, true];

/// The decoratives' pipelines, shapes and this frame's instances.
pub(super) struct CoverPass {
    /// Drawn alone, and after the depth prepass.
    pipeline: [wgpu::RenderPipeline; 2],
    prepass: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Each shape's indices (first, count) and base vertex, in `CoverShape` order.
    shapes: [(u32, u32, i32); SHAPES],
    instances: wgpu::Buffer,
    capacity: usize,
    /// This frame's instances of each shape, one after the other.
    counts: [u32; SHAPES],
}

impl CoverPass {
    /// `layouts`: globals, shadow sampling, the atmosphere's tables, ambient occlusion.
    pub(super) fn new(device: &wgpu::Device, groups: [&wgpu::BindGroupLayout; 4]) -> Self {
        let source = concat!(
            include_str!("../shaders/ao_sample.wgsl"),
            "\n",
            include_str!("../shaders/lighting.wgsl"),
            "\n",
            include_str!("../shaders/cover.wgsl")
        );
        let module = shader(device, "cover", source);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cover"),
            bind_group_layouts: &groups.map(Some),
            immediate_size: 0,
        });
        let pipeline = |depth_stencil| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cover"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &layouts(),
                },
                // Blades are seen from both sides.
                primitive: wgpu::PrimitiveState::default(),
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
        let prepass = prepass_pipeline(
            device,
            "cover prepass",
            groups[0],
            &module,
            "vs_main",
            &layouts(),
            None,
        );
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let ranges = shapes().map(|(v, i)| {
            let small = |n: usize| u32::try_from(n).expect("small mesh");
            let base = i32::try_from(vertices.len()).expect("small mesh");
            let range = (small(indices.len()), small(i.len()), base);
            vertices.extend(v);
            indices.extend(i);
            range
        });
        let buffer = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Self {
            pipeline: [scene_depth_state(), after_prepass_depth_state()].map(pipeline),
            prepass,
            vertices: buffer(
                "cover vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "cover indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            shapes: ranges,
            instances: instance_buffer(device, 1024),
            capacity: 1024,
            counts: [0; SHAPES],
        }
    }

    /// This frame's instances: each shape's, in `CoverShape` order.
    pub(super) fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shapes: &[Vec<CoverInstance>; SHAPES],
    ) {
        let total = shapes.iter().map(Vec::len).sum::<usize>();
        if total > self.capacity {
            self.capacity = total.next_power_of_two();
            self.instances = instance_buffer(device, self.capacity);
        }
        let mut at = 0;
        for (k, list) in shapes.iter().enumerate() {
            queue.write_buffer(&self.instances, at, bytemuck::cast_slice(list));
            at += std::mem::size_of_val(list.as_slice()) as u64;
            self.counts[k] = u32::try_from(list.len()).expect("instance count");
        }
    }

    /// Draws the shapes that are `whole` ([`WHOLE`]) or those that are not.
    fn issue(&self, pass: &mut wgpu::RenderPass<'_>, whole: bool) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_vertex_buffer(1, self.instances.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let mut first = 0;
        for (k, (&(start, count, base), &n)) in self.shapes.iter().zip(&self.counts).enumerate() {
            if n > 0 && WHOLE[k] == whole {
                pass.draw_indexed(start..start + count, base, first..first + n);
            }
            first += n;
        }
    }

    /// Draws the decoratives into the scene pass (globals bound at group 0).
    pub(super) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        groups: [&wgpu::BindGroup; 3],
        prepassed: bool,
    ) {
        if self.counts == [0; SHAPES] {
            return;
        }
        for (k, group) in groups.into_iter().enumerate() {
            pass.set_bind_group(u32::try_from(k + 1).expect("four groups"), group, &[]);
        }
        pass.set_pipeline(&self.pipeline[usize::from(prepassed)]);
        self.issue(pass, true);
        pass.set_pipeline(&self.pipeline[0]);
        self.issue(pass, false);
    }

    /// Draws them into the depth prepass (globals bound by the caller).
    pub(super) fn draw_prepass(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.counts != [0; SHAPES] {
            pass.set_pipeline(&self.prepass);
            self.issue(pass, true);
        }
    }
}

fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cover instances"),
        size: (capacity * std::mem::size_of::<CoverInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
