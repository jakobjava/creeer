//! Bloom (ADR-0169, `bloom.wgsl`): what is brighter than the display's white, spread about it by
//! a chain of ever smaller pictures and back up. After Bevy's (MIT or Apache-2.0: CREDITS.md).

use super::*;

/// So many levels, the first half the picture's size: at 1080 lines the last is 16 high.
const LEVELS: u32 = 6;

pub(super) struct BloomPass {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    levels: Vec<wgpu::TextureView>,
    /// What each level is made from: the scene for the first, then each level.
    from: Vec<wgpu::BindGroup>,
}

impl BloomPass {
    pub(super) fn new(
        device: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        targets: &Targets,
        exposure: &wgpu::Buffer,
    ) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom input"),
            entries: &[
                entry(0, picture()),
                entry(
                    1,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let module = shader(device, "bloom", include_str!("../shaders/bloom.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom"),
            bind_group_layouts: &[Some(globals_layout), Some(&layout)],
            immediate_size: 0,
        });
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = |fragment, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mut out = Self {
            sampler: smooth(device),
            first: pipeline("fs_first", None),
            down: pipeline("fs_down", None),
            up: pipeline(
                "fs_up",
                Some(wgpu::BlendState {
                    color: add,
                    alpha: add,
                }),
            ),
            layout,
            levels: Vec::new(),
            from: Vec::new(),
        };
        out.rebind(device, targets, exposure);
        out
    }

    /// Its levels made anew for `targets`' size.
    pub(super) fn rebind(
        &mut self,
        device: &wgpu::Device,
        targets: &Targets,
        exposure: &wgpu::Buffer,
    ) {
        let whole = targets.hdr_resolved.texture().size();
        let level = |n: u32| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("bloom"),
                size: wgpu::Extent3d {
                    width: (whole.width >> (n + 1)).max(1),
                    height: (whole.height >> (n + 1)).max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        };
        self.levels = (0..LEVELS).map(level).collect();
        self.from = std::iter::once(&targets.hdr_resolved)
            .chain(&self.levels)
            .map(|view| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("bloom input"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: exposure.as_entire_binding(),
                        },
                    ],
                })
            })
            .collect();
    }

    /// The picture tonemapping adds, and how it samples it.
    pub(super) fn result(&self) -> (&wgpu::TextureView, &wgpu::Sampler) {
        (&self.levels[0], &self.sampler)
    }

    pub(super) fn encode(&self, encoder: &mut wgpu::CommandEncoder, globals: &wgpu::BindGroup) {
        let mut draw = |pipeline, from: usize, to: usize, keeps: bool| {
            let load = if keeps {
                wgpu::LoadOp::Load
            } else {
                wgpu::LoadOp::Clear(wgpu::Color::BLACK)
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.levels[to],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, globals, &[]);
            pass.set_bind_group(1, &self.from[from], &[]);
            pass.draw(0..3, 0..1);
        };
        // (`from[0]` is the scene, `from[n + 1]` level n.)
        draw(&self.first, 0, 0, false);
        for n in 1..self.levels.len() {
            draw(&self.down, n, n, false);
        }
        for n in (1..self.levels.len()).rev() {
            draw(&self.up, n + 1, n - 1, true);
        }
    }
}

/// A colour picture sampled smoothly.
pub(super) fn picture() -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    }
}

fn smooth(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("bloom"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}
