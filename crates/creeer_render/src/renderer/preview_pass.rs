//! Translucent placement preview pass: draws `Scene::previews` with alpha blending, depth-tested
//! against opaque geometry without writing depth or casting shadows.

use super::mesh_pass::{create_instance_buffer, instanced_vertex_layouts};
use super::*;
use crate::scene::{Preview, srgb_to_linear};
use creeer_math::glam::DVec3;

pub(super) struct PreviewPass {
    pipeline: wgpu::RenderPipeline,
    instances: wgpu::Buffer,
    capacity: usize,
    scratch: Vec<InstanceRaw>,
    draws: Vec<(usize, u32)>,
}

impl PreviewPass {
    pub(super) fn new(device: &wgpu::Device, globals_layout: &wgpu::BindGroupLayout) -> Self {
        let source = include_str!("../shaders/preview.wgsl");
        let module = shader(device, "preview", source);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("preview"),
            bind_group_layouts: &[Some(globals_layout)],
            immediate_size: 0,
        });
        let layouts = instanced_vertex_layouts();
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("preview"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_preview"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &layouts,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: scene_multisample(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_preview"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let capacity = 16;
        Self {
            pipeline,
            instances: create_instance_buffer(device, capacity),
            capacity,
            scratch: Vec::new(),
            draws: Vec::new(),
        }
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        meshes: &MeshArena,
        previews: &[Preview],
        camera: DVec3,
    ) {
        self.scratch.clear();
        self.draws.clear();
        for p in previews {
            let Some(&levels) = meshes
                .meshes
                .get(p.mesh.slot as usize)
                .filter(|l| l.generation == p.mesh.generation && l.count > 0)
            else {
                continue;
            };
            let [r, g, b] = p.color.map(srgb_to_linear);
            let idx = u32::try_from(self.scratch.len()).expect("preview count");
            self.scratch.push(InstanceRaw {
                rotation: p.frame.rotation.as_quat().to_array(),
                position: (p.frame.position - camera).as_vec3().to_array(),
                metalness: 0.0,
                scale: p.scale.to_array(),
                surface: 0,
                color: [r, g, b, p.alpha.clamp(0.0, 1.0)],
            });
            self.draws.push((levels.first, idx));
        }
        if self.scratch.is_empty() {
            return;
        }
        if self.scratch.len() > self.capacity {
            self.capacity = self.scratch.len().next_power_of_two();
            self.instances = create_instance_buffer(device, self.capacity);
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.scratch));
    }

    pub(super) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        meshes: &MeshArena,
        mesh_pass: &MeshPass,
    ) {
        if self.draws.is_empty() {
            return;
        }
        let Some((vertices, indices)) = mesh_pass.geometry() else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_vertex_buffer(1, self.instances.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        for &(range_idx, inst) in &self.draws {
            let range = meshes.ranges[range_idx];
            pass.draw_indexed(
                range.first_index..range.first_index + range.index_count,
                range.base_vertex,
                inst..inst + 1,
            );
        }
    }
}
