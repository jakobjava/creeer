//! Instanced mesh rendering (camera view and shadow casters share one instance buffer).

use super::levels;
use super::palette::GpuPalette;
use super::skin_layout::skinned_vertex_layouts;
use super::skin_pass::SkinPass;
use super::*;
use crate::scene::Instance;
use creeer_math::glam::DVec3;
use gather::Cull;
pub(super) use gather::create_instance_buffer;
pub(crate) use gather::{Draw, MeshBuffers, instanced_vertex_layouts};

#[path = "mesh_gather.rs"]
mod gather;

/// Instanced mesh rendering. One instance buffer holds the instances visible to the camera,
/// followed by the shadow casters of each cascade.
pub(super) struct MeshPass {
    /// Procedural meshes, in their instance's material: drawn alone, and after the depth
    /// prepass (ambient occlusion on).
    plain: [wgpu::RenderPipeline; 2],
    /// Models, with the full surface (ADR-0026; zero `discard` for Early-Z): alone, and after prepass.
    model: [wgpu::RenderPipeline; 2],
    /// Single-sided cutout meshes (cross-fading tree wood): alone, and after prepass.
    cutout: [wgpu::RenderPipeline; 2],
    /// Instanced two-sided cutout meshes (botanical leaf-spray cards): alone, and after prepass.
    foliage: [wgpu::RenderPipeline; 2],
    /// Skinned characters (G1.3e), drawn two-sided: alone, and after the prepass.
    two_sided: [wgpu::RenderPipeline; 2],
    /// Depth only, for the prepass: plain, opaque model, skinned, cutout 1-sided, cutout 2-sided.
    prepass: [wgpu::RenderPipeline; 5],
    /// The tokens model vertices name and the noise (bind group 2).
    palette: GpuPalette,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    pass_scratch: Vec<Vec<InstanceRaw>>,
    /// Retained per-pass draw lists, cleared (not rebuilt) each `prepare`.
    pass_draws: Vec<Vec<Draw>>,
    scratch: Vec<InstanceRaw>,
    draws: Vec<Draw>,
    model_draws: Vec<Draw>,
    cutout_draws: Vec<Draw>,
    foliage_draws: Vec<Draw>,
    pub(super) shadow_draws: [Vec<Draw>; CASCADES],
    pub(super) shadow_cutout_draws: [Vec<Draw>; CASCADES],
    buckets: Vec<Vec<InstanceRaw>>,
}

impl MeshPass {
    pub(super) fn new(
        device: &wgpu::Device,
        palette: GpuPalette,
        globals_layout: &wgpu::BindGroupLayout,
        shadow_sample_layout: &wgpu::BindGroupLayout,
        ao_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let source = concat!(
            include_str!("../shaders/ao_sample.wgsl"),
            "\n",
            include_str!("../shaders/heatmap.wgsl"),
            "\n",
            include_str!("../shaders/lighting.wgsl"),
            "\n",
            include_str!("../shaders/surface.wgsl"),
            "\n",
            include_str!("../shaders/parts.wgsl"),
            "\n",
            include_str!("../shaders/foliage_cutout.wgsl"),
            "\n",
            include_str!("../shaders/foliage.wgsl"),
            "\n",
            include_str!("../shaders/mesh.wgsl")
        );
        let module = shader(device, "mesh", source);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mesh"),
            bind_group_layouts: &[
                Some(globals_layout),
                Some(shadow_sample_layout),
                Some(&palette.layout),
                Some(ao_layout),
            ],
            immediate_size: 0,
        });
        let (plain_layouts, skinned_layouts) =
            (instanced_vertex_layouts(), skinned_vertex_layouts());
        let pipeline = |label, vertex, fragment, depth_stencil, skinned: bool, cull_mode| {
            let buffers: &[_] = if skinned {
                &skinned_layouts
            } else {
                &plain_layouts
            };
            scene_mesh_pipeline(
                device,
                label,
                &layout,
                &module,
                vertex,
                fragment,
                depth_stencil,
                buffers,
                cull_mode,
            )
        };
        let back = Some(wgpu::Face::Back);
        let depths = || [scene_depth_state(), after_prepass_depth_state()];
        let prepass = |label, vertex, skinned: bool| {
            let (buffers, cull): (&[_], _) = if skinned {
                (&skinned_layouts, None)
            } else {
                (&plain_layouts, back)
            };
            prepass_pipeline(
                device,
                label,
                globals_layout,
                &module,
                vertex,
                buffers,
                cull,
            )
        };
        let cut_pre = |label, cull| {
            cutout_prepass_pipeline(
                device,
                label,
                globals_layout,
                &palette.layout,
                &module,
                "vs_prepass_cutout",
                "fs_prepass_cutout",
                &plain_layouts,
                cull,
            )
        };
        let instance_capacity = 1024;
        Self {
            plain: depths().map(|d| pipeline("mesh", "vs_plain", "fs_plain", d, false, back)),
            model: depths().map(|d| pipeline("model", "vs_main", "fs_opaque", d, false, back)),
            cutout: depths().map(|d| pipeline("cutout", "vs_main", "fs_cutout", d, false, back)),
            foliage: depths().map(|d| pipeline("foliage", "vs_main", "fs_cutout", d, false, None)),
            two_sided: depths()
                .map(|d| pipeline("two-sided", "vs_main", "fs_two_sided", d, true, None)),
            prepass: [
                prepass("mesh prepass", "vs_plain", false),
                prepass("model prepass", "vs_main", false),
                prepass("two-sided prepass", "vs_main", true),
                cut_pre("cutout prepass", back),
                cut_pre("foliage prepass", None),
            ],
            palette,
            vertices: None,
            indices: None,
            instances: create_instance_buffer(device, instance_capacity),
            instance_capacity,
            pass_scratch: vec![Vec::new(); 1 + CASCADES],
            pass_draws: vec![Vec::new(); 1 + CASCADES],
            scratch: Vec::new(),
            draws: Vec::new(),
            model_draws: Vec::new(),
            cutout_draws: Vec::new(),
            foliage_draws: Vec::new(),
            shadow_draws: std::array::from_fn(|_| Vec::new()),
            shadow_cutout_draws: std::array::from_fn(|_| Vec::new()),
            buckets: vec![Vec::new(); (1 + CASCADES) * gather::MAX_LEVELS],
        }
    }

    pub(super) fn upload_meshes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[MeshVertex],
        indices: &[u32],
    ) {
        let make = |label, bytes: &[u8], usage| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        self.vertices = Some(make(
            "mesh vertices",
            bytemuck::cast_slice(vertices),
            wgpu::BufferUsages::VERTEX,
        ));
        self.indices = Some(make(
            "mesh indices",
            bytemuck::cast_slice(indices),
            wgpu::BufferUsages::INDEX,
        ));
    }

    /// Culls (camera frustum and per-cascade caster tests), converts and uploads all
    /// instances; records the draw lists. Meshes with levels of detail are drawn at the level
    /// each instance needs (`levels.rs`), for a viewport `focal` pixels over 2·tan(fov/2).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        meshes: &MeshArena,
        scene: &Scene,
        camera: &Camera,
        view_proj: Mat4,
        focal: f32,
        shadows: Option<(&[Cascade; CASCADES], &LightBasis)>,
    ) -> RenderStats {
        let frustum = Frustum::from_view_projection(view_proj);
        for list in &mut self.pass_scratch {
            list.clear();
        }
        // Draws are recorded relative to each pass's own list, then offset when concatenated.
        // The lists are retained scratch (taken out so `gather_mesh` can borrow the pass).
        for list in &mut self.pass_draws {
            list.clear();
        }
        let mut pass_draws = std::mem::take(&mut self.pass_draws);
        let mut stats = RenderStats::default();
        let cull = Cull {
            camera: camera.position,
            frustum,
            shadows,
            focal,
        };
        for (mesh, batch) in scene.batches.iter().enumerate() {
            if let Some(&levels) = meshes.meshes.get(mesh) {
                // A batch added under before this slot's mesh was removed and reused
                // belongs to the old generation: it draws nothing of the new tenant.
                if scene.batch_generations.get(mesh) == Some(&levels.generation) {
                    self.gather_mesh(&mut pass_draws, meshes, levels, batch, &cull, &mut stats);
                }
            }
        }

        self.scratch.clear();
        for (p, list) in self.pass_scratch.iter().enumerate() {
            let offset = u32::try_from(self.scratch.len()).expect("instance count");
            for draw in &mut pass_draws[p] {
                draw.first_instance += offset;
            }
            self.scratch.extend_from_slice(list);
        }
        self.draws.clear();
        self.model_draws.clear();
        self.cutout_draws.clear();
        self.foliage_draws.clear();
        for draw in pass_draws[0].drain(..) {
            let r = meshes.ranges[draw.range];
            if !r.model {
                self.draws.push(draw);
            } else if r.two_sided {
                self.foliage_draws.push(draw);
            } else if r.cutout && !draw.solid {
                self.cutout_draws.push(draw);
            } else {
                self.model_draws.push(draw);
            }
        }
        for c in 0..CASCADES {
            self.shadow_draws[c].clear();
            self.shadow_cutout_draws[c].clear();
            for draw in pass_draws[1 + c].drain(..) {
                if meshes.ranges[draw.range].cutout && !draw.solid {
                    self.shadow_cutout_draws[c].push(draw);
                } else {
                    self.shadow_draws[c].push(draw);
                }
            }
        }
        self.pass_draws = pass_draws;

        stats.instances_drawn = self.pass_scratch[0].len();
        stats.shadow_instances = self.pass_scratch[1..].iter().map(Vec::len).sum();
        stats.draw_calls = self.draws.len()
            + self.model_draws.len()
            + self.cutout_draws.len()
            + self.foliage_draws.len()
            + self.shadow_draws.iter().map(Vec::len).sum::<usize>()
            + self.shadow_cutout_draws.iter().map(Vec::len).sum::<usize>();

        if self.scratch.len() > self.instance_capacity {
            self.instance_capacity = self.scratch.len().next_power_of_two();
            self.instances = create_instance_buffer(device, self.instance_capacity);
        }
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.scratch));
        stats
    }

    pub(super) fn geometry(&self) -> Option<(&wgpu::Buffer, &wgpu::Buffer)> {
        Some((self.vertices.as_ref()?, self.indices.as_ref()?))
    }

    pub(super) fn buffers(&self) -> Option<MeshBuffers<'_>> {
        Some(MeshBuffers {
            vertices: self.vertices.as_ref()?,
            indices: self.indices.as_ref()?,
            instances: &self.instances,
        })
    }

    pub(super) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        meshes: &MeshArena,
        shadow_sampling: &wgpu::BindGroup,
        ao: &wgpu::BindGroup,
        prepassed: bool,
        skin: &SkinPass,
    ) {
        pass.set_bind_group(1, shadow_sampling, &[]);
        pass.set_bind_group(2, &self.palette.bind_group, &[]);
        pass.set_bind_group(3, ao, &[]);
        let p = usize::from(prepassed);
        if let Some(buffers) = self.buffers() {
            if !self.draws.is_empty() {
                pass.set_pipeline(&self.plain[p]);
                buffers.draw(pass, meshes, &self.draws);
            }
            if !self.model_draws.is_empty() {
                pass.set_pipeline(&self.model[p]);
                buffers.draw(pass, meshes, &self.model_draws);
            }
            if !self.cutout_draws.is_empty() {
                pass.set_pipeline(&self.cutout[p]);
                buffers.draw(pass, meshes, &self.cutout_draws);
            }
            if !self.foliage_draws.is_empty() {
                pass.set_pipeline(&self.foliage[p]);
                buffers.draw(pass, meshes, &self.foliage_draws);
            }
        }
        if !skin.camera_draws.is_empty() {
            pass.set_pipeline(&self.two_sided[p]);
            skin.draw(pass, &skin.camera_draws);
        }
    }

    /// Draws the camera's meshes into the depth prepass (globals bound by the caller).
    pub(super) fn draw_prepass(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        meshes: &MeshArena,
        skin: &SkinPass,
    ) {
        if let Some(buffers) = self.buffers() {
            for (pipeline, draws) in [
                (&self.prepass[0], &self.draws),
                (&self.prepass[1], &self.model_draws),
            ] {
                if !draws.is_empty() {
                    pass.set_pipeline(pipeline);
                    buffers.draw(pass, meshes, draws);
                }
            }
            if !self.cutout_draws.is_empty() || !self.foliage_draws.is_empty() {
                pass.set_bind_group(2, &self.palette.bind_group, &[]);
                if !self.cutout_draws.is_empty() {
                    pass.set_pipeline(&self.prepass[3]);
                    buffers.draw(pass, meshes, &self.cutout_draws);
                }
                if !self.foliage_draws.is_empty() {
                    pass.set_pipeline(&self.prepass[4]);
                    buffers.draw(pass, meshes, &self.foliage_draws);
                }
            }
        }
        if !skin.camera_draws.is_empty() {
            pass.set_pipeline(&self.prepass[2]);
            skin.draw(pass, &skin.camera_draws);
        }
    }

    /// The palette's per-character slots (G1.3e).
    pub(super) fn palette(&self) -> &GpuPalette {
        &self.palette
    }

    /// The palette, mutably (its retained per-character colour scratch).
    pub(super) fn palette_mut(&mut self) -> &mut GpuPalette {
        &mut self.palette
    }

    /// Replaces the palette model vertices name.
    pub(super) fn set_palette(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        palette: &creeer_art::Palette,
    ) {
        self.palette.set(device, queue, palette);
    }
}
