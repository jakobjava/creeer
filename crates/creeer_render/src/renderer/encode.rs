//! Per-frame command recording: globals, culling, shadow, scene, tonemap and UI passes.

use super::*;
use sky::sky_globals;

#[path = "encode_sky.rs"]
mod sky;

/// Per-frame constants (must match globals.wgsl).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct Globals {
    view_proj: [[f32; 4]; 4],
    sun_direction: [f32; 4],
    sun_color: [f32; 4],
    sky_ambient: [f32; 4],
    ground_ambient: [f32; 4],
    up: [f32; 4],
    params: [f32; 4],
    camera_forward: [f32; 4],
    cascades: [[[f32; 4]; 4]; CASCADES],
    cascade_far: [f32; 4],
    cascade_texel: [f32; 4],
    inv_view_proj: [[f32; 4]; 4],
    atmo_rayleigh: [f32; 4],
    atmo_mie: [f32; 4],
    atmo_geometry: [f32; 4],
    sun_irradiance: [f32; 4],
    ground_albedo: [f32; 4],
    heatmap: [f32; 4],
    sky_irradiance: [[f32; 4]; SKY_TABLE],
    sea: [f32; 4],
    sea_axis: [f32; 4],
    sea_center: [f32; 4],
    sea_color: [f32; 4],
    ground_layers: [[f32; 4]; 4],
    ground_grain: [f32; 4],
    ground_density: [f32; 4],
    ground_canopy: [f32; 4],
}

/// The sky's light as an eye used to the shade sees it: a grey thing in the open shade is taken
/// for grey, though what lights it is blue (von Kries 1902; about 60 % complete for a scene seen
/// at once: Fairchild 1996).
fn adapted(sky: [f32; 3]) -> [f32; 3] {
    const COMPLETE: f32 = 0.6;
    let grey = 0.2126 * sky[0] + 0.7152 * sky[1] + 0.0722 * sky[2];
    sky.map(|c| c + COMPLETE * (grey - c))
}

impl Renderer {
    /// Records all passes of one frame into command buffers targeting `output`.
    pub(super) fn encode(
        &mut self,
        frame: &Frame<'_>,
        output: &wgpu::TextureView,
        after: Option<&dyn Fn(&mut wgpu::CommandEncoder)>,
        snap_exposure: bool,
    ) {
        // Exposure adapts over real time; screenshots (no history) jump to the target.
        let now = std::time::Instant::now();
        let adaptation_dt = self
            .last_frame
            .map_or(0.0, |last| (now - last).as_secs_f32().min(0.25));
        let snap_exposure = snap_exposure || self.last_frame.is_none();
        self.last_frame = Some(now);
        if let Some(timer) = &mut self.timer {
            // Takes in the timestamps of frames the GPU has finished, without waiting.
            let _ = self.device.poll(wgpu::PollType::Poll);
            timer.collect();
            timer.begin();
        }

        // Upload meshes registered since the last frame.
        if let Some((vertices, indices)) = self.meshes.take_upload() {
            self.mesh_pass
                .upload_meshes(&self.device, &self.queue, vertices, indices);
        }

        #[allow(clippy::cast_precision_loss)] // window sizes are far below 2^24
        let aspect = self.size.0 as f32 / self.size.1 as f32;
        let view_proj = frame.camera.view_projection(aspect);
        // A length l at distance d spans l·focal/d pixels.
        #[allow(clippy::cast_precision_loss)]
        let focal = self.size.1 as f32 / (2.0 * (0.5 * frame.camera.fov_y).tan());
        let lighting = frame.lighting;
        let shadows_on = lighting.shadow_distance > 0.0;
        let basis = LightBasis::new(lighting.sun_direction);
        let cascades = compute_cascades(
            frame.camera,
            aspect,
            &basis,
            lighting.shadow_distance.max(1.0),
            self.shadows.size(),
        );
        let rgb = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
        let sky_irradiance = self.sky_table(frame.sky);
        let globals = Globals {
            sky_irradiance,
            view_proj: view_proj.to_cols_array_2d(),
            sun_direction: lighting.sun_direction.as_vec3().extend(0.0).to_array(),
            sun_color: rgb(lighting.sun_color),
            sky_ambient: rgb(adapted(lighting.sky_ambient)),
            ground_ambient: rgb(lighting.ground_ambient),
            up: lighting.up.as_vec3().extend(0.0).to_array(),
            #[allow(clippy::cast_precision_loss)] // map sizes are small powers of two
            params: [
                lighting.exposure,
                self.shadows.size() as f32,
                adaptation_dt,
                f32::from(u8::from(snap_exposure)),
            ],
            // Shadow distance 0 disables sampling in the shader (every depth is "beyond").
            camera_forward: frame
                .camera
                .forward()
                .as_vec3()
                .extend(lighting.shadow_distance.max(0.0))
                .to_array(),
            cascades: cascades.map(|c: Cascade| c.view_proj.to_cols_array_2d()),
            cascade_far: cascades.map(|c| c.far),
            cascade_texel: cascades.map(|c| c.texel),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            heatmap: frame
                .heatmap
                .map_or([0.0; 4], |h| [1.0, h.min, h.max, h.palette.shader_id()]),
            ground_layers: self.terrain.layers.layers,
            ground_grain: self.terrain.layers.grain,
            ground_density: self.terrain.layers.density,
            ground_canopy: self.terrain.layers.canopy,
            ..sky_globals(frame.sky, frame.camera)
        };
        self.queue
            .write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));
        self.shadows.write_cascades(&self.queue, &cascades);
        if let Some(sky) = frame.sky {
            self.sky_pipeline.prepare(&self.queue, &sky.atmosphere);
        }

        let preparing = std::time::Instant::now();
        self.stats = self.mesh_pass.prepare(
            &self.device,
            &self.queue,
            &self.meshes,
            frame.scene,
            frame.camera,
            view_proj,
            focal,
            shadows_on.then_some((&cascades, &basis)),
        );
        self.skin.prepare(
            &self.device,
            &self.queue,
            &frame.scene.characters,
            frame.camera.position,
            &Frustum::from_view_projection(view_proj),
            shadows_on.then_some((&cascades, &basis)),
            focal,
            self.mesh_pass.palette().slot_base(),
        );
        for (slot, colours) in &self.skin.colours {
            (self.mesh_pass.palette_mut()).write_colours(&self.queue, *slot, colours);
        }
        self.terrain.prepare(
            &self.device,
            &self.queue,
            frame.terrain,
            frame.terrain_frames,
            frame.camera.position,
            &Frustum::from_view_projection(view_proj),
            shadows_on.then_some((&cascades, &basis)),
        );
        self.stats.terrain_chunks_drawn = self.terrain.drawn();
        self.stats.terrain_triangles = self.terrain.triangles;
        self.stats.terrain_draws = self.terrain.draw_count(self.ao.on());
        self.stats.prepare_ms = preparing.elapsed().as_secs_f32() * 1e3;
        frame
            .lines
            .write_vertices(frame.camera.position, &mut self.line_vertices);
        let line_count = self
            .line_pass
            .prepare(&self.device, &self.queue, &self.line_vertices);
        self.preview_pass.prepare(
            &self.device,
            &self.queue,
            &self.meshes,
            &frame.scene.previews,
            frame.camera.position,
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });

        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.size.0, self.size.1],
            pixels_per_point: frame.overlay.as_ref().map_or(1.0, |o| o.pixels_per_point),
        };
        // The frame's commands accumulate in the retained list (`submit` drains it).
        self.commands.clear();
        if let Some(overlay) = &frame.overlay {
            let mut ui = self.egui.update_buffers(
                &self.device,
                &self.queue,
                &mut encoder,
                overlay.primitives,
                &screen,
            );
            self.commands.append(&mut ui);
        }

        // The characters skinned, for every pass that draws them.
        self.skin
            .encode(&self.device, &mut encoder, self.timer.as_ref());

        // Pass 0: sun shadow cascades (cleared even when disabled, so sampling stays valid).
        self.shadows.encode(
            &mut encoder,
            &self.globals_bind_group,
            &self.mesh_pass.palette().bind_group,
            self.mesh_pass.buffers().as_ref(),
            &self.meshes,
            &self.mesh_pass.shadow_draws,
            &self.mesh_pass.shadow_cutout_draws,
            &self.terrain,
            &self.skin,
            self.timer.as_ref(),
        );

        let prepassed = self.encode_occlusion(
            &mut encoder,
            frame.camera,
            aspect,
            frame.lighting.sun_direction,
        );

        // Pass 1c: 3D scene into the multisampled HDR target, resolved to a single sample.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                timestamp_writes: self.timer.as_ref().and_then(|t| t.render("scene")),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.hdr_msaa,
                    depth_slice: None,
                    resolve_target: Some(&self.targets.hdr_resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(frame.clear_color),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        // Reversed-Z: 0 is infinitely far away.
                        load: if prepassed {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(0.0)
                        },
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            self.mesh_pass.draw(
                &mut pass,
                &self.meshes,
                &self.shadows.sample_bind_group,
                &self.ao.sample_bind_group,
                prepassed,
                &self.skin,
            );
            self.terrain.draw(
                &mut pass,
                &self.shadows.sample_bind_group,
                self.sky_pipeline.luts().1,
                &self.ao.sample_bind_group,
                prepassed,
            );
            if frame.sky.is_some_and(|s| s.sea.is_some()) {
                self.sea.draw(&mut pass, self.sky_pipeline.luts().1);
            }
            if frame.sky.is_some() {
                self.sky_pipeline.draw(&mut pass);
            }
            self.preview_pass
                .draw(&mut pass, &self.meshes, &self.mesh_pass);
            self.line_pass.draw(&mut pass, line_count);
        }

        // Measure the image and adapt the exposure (compute), then tonemap with it.
        self.exposure.encode(
            &self.queue,
            &mut encoder,
            &self.globals_bind_group,
            self.size,
            self.timer.as_ref(),
        );

        self.tonemap.bloom(&mut encoder, &self.globals_bind_group);
        // Pass 2: tonemap HDR → output.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tonemap"),
                timestamp_writes: self.timer.as_ref().and_then(|t| t.render("tonemap")),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            self.tonemap.draw(&mut pass);
        }

        // Pass 3: UI on top.
        if let Some(overlay) = &frame.overlay {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ui"),
                    timestamp_writes: self.timer.as_ref().and_then(|t| t.render("ui")),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: output,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            self.egui.render(&mut pass, overlay.primitives, &screen);
        }

        if let Some(after) = after {
            after(&mut encoder);
        }
        if let Some(timer) = &mut self.timer {
            timer.resolve(&mut encoder);
        }
        // wgpu checks and translates the recorded passes here: most of the CPU's side.
        let finishing = std::time::Instant::now();
        self.commands.push(encoder.finish());
        self.stats.finish_ms = finishing.elapsed().as_secs_f32() * 1e3;
        self.stats.encode_ms = now.elapsed().as_secs_f32() * 1e3;
    }
}
