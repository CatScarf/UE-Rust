use super::*;

impl FDynamicRHI for FD3D12DynamicRHI {
    /// Preserve valid history while forcing the next frame through the scene pipeline.
    fn request_temporal_update(&mut self) -> Result<(), String> {
        self.temporal_update = true;
        Ok(())
    }

    /// Gather only the requested temporal producers during a warm presentation.
    fn request_history_sample(&mut self) -> Result<(), String> {
        if self.sample_histories || self.dump_path.is_some() || self.last_histories.is_some() {
            return Err("Another frame readback is pending".into());
        }
        self.sample_histories = true;
        Ok(())
    }

    /// Transfer the previous presentation's measured state to the editor.
    fn take_history_sample(&mut self) -> Option<render_core::dump_gpu::FTemporalHistorySample> {
        self.last_histories.take()
    }

    /// Consume a capture request exactly once at the next frame boundary.
    fn dump_gpu(&mut self, directory: std::path::PathBuf) -> Result<(), String> {
        if self.dump_path.is_some() {
            return Err("A frame capture is already pending".into());
        }
        self.dump_path = Some(directory);
        Ok(())
    }

    /// Report native depth-tested GBuffer rendering support.
    fn supports_base_pass(&self) -> bool {
        self.base_pass.is_some()
    }

    /// Stage the posed mesh and preserve the device cache between editor frames.
    fn set_mesh_preview(&mut self, request: Option<rhi::FRHIMeshPreview>) -> Result<(), String> {
        let Some(mut pass) = self.mesh_preview.take() else {
            return if request.is_some() {
                Err("Missing native skeletal preview shaders".into())
            } else {
                Ok(())
            };
        };
        let result = pass.prepare(self, request);
        self.mesh_preview = Some(pass);
        result.map_err(|e| format!("Stage posed mesh: {e}"))
    }

    /// Report the mounted channel mask permutation.
    fn supports_texture_preview(&self) -> bool {
        self.preview.is_some()
    }

    /// Prepare the preview quad and image before frame command recording.
    fn set_texture_preview(
        &mut self,
        request: Option<rhi::FRHITexturePreview>,
    ) -> Result<(), String> {
        let Some(mut preview) = self.preview.take() else {
            return if request.is_none() {
                Ok(())
            } else {
                Err("Texture preview shader unavailable".into())
            };
        };
        let result = preview.prepare(self, request);
        self.preview = Some(preview);
        result.map_err(|e| format!("Stage texture preview: {e}"))
    }

    /// Check the optional editor shader pair before collecting visible geometry.
    fn supports_hit_proxies(&self) -> bool {
        self.hit_proxy.is_some()
    }

    /// Draw visible identifiers into a private depth-tested selection buffer.
    fn hit_proxies(&mut self, pass: &rhi::FRHIHitProxyPass<'_>) -> Result<Option<Vec<u8>>, String> {
        let Some(mut pipeline) = self.hit_proxy.take() else {
            return Ok(None);
        };
        let output = pipeline.draw(self, pass);
        self.hit_proxy = Some(pipeline);
        output
            .map(Some)
            .map_err(|e| format!("Draw hit proxies: {e}"))
    }

    /// Request timestamp collection without allocating a backbuffer readback.
    fn set_gpu_timing(&mut self, enabled: bool) {
        self.profile_gpu = enabled;
    }

    /// Expose completed GPU intervals independently of the host presentation duration.
    fn gpu_timings(&self) -> Option<rhi::FGPUTimings> {
        self.timings
    }

    /// Draw the global scene pass into the actual DXGI backbuffer.
    fn draw(&mut self, frame: FRHIFrame<'_>) -> Result<Option<Vec<u8>>, String> {
        let (w, h) = (frame.width, frame.height);
        self.view_frame_index = frame.view_frame_index;
        if w == 0
            || h == 0
            || w > 16384
            || h > 16384
            || frame.slate.len() != w as usize * h as usize * 4
            || frame.layout.byte_count() < 80
        {
            return Err("Invalid native frame dimensions or inputs".into());
        }
        for view in frame.additional_views {
            let [l, t, r, b] = view.scissor;
            if let Some(pass) = &view.base_pass
                && pass.rect != [l as u32, t as u32, r.abs_diff(l), b.abs_diff(t)]
            {
                return Err(format!(
                    "GBuffer {:?} outside secondary scissor {:?}",
                    pass.rect, view.scissor
                ));
            }
            if l < 0
                || t < 0
                || r <= l
                || b <= t
                || r > w as i32
                || b > h as i32
                || !view.scene_offset.is_multiple_of(16)
                || view.scene_offset.saturating_add(6 * 16) > frame.layout.byte_count()
            {
                return Err(format!(
                    "Invalid secondary view {:?} at {}",
                    view.scissor, view.scene_offset
                ));
            }
        }
        if (w, h) != self.size {
            self.chain
                .resize(&self.device, (w, h))
                .map_err(|e| format!("Resize viewport: {e}"))?;
            self.size = (w, h);
        }
        if let Some(preview) = &mut self.mesh_preview {
            preview
                .resize(&self.device, self.size)
                .map_err(|e| format!("Mesh viewport: {e}"))?;
        }
        self.prepare_atmosphere_luts(&frame.layout.external_images)
            .map_err(|e| format!("Prepare atmospheric scattering textures: {e}"))?;
        if self.blue_noise.is_none()
            && let Some(noise) = frame.blue_noise
        {
            self.blue_noise = Some(
                self.create_sampled_texture(noise.extent, &[noise.texels.as_flattened()], false)
                    .map_err(|e| format!("Upload reflection noise: {e}"))?,
            );
        }
        if let Some(table) = frame.preintegrated_gf {
            self.prepare_environment_brdf(table)
                .map_err(|e| format!("Prepare system textures: {e}"))?;
        }
        if let Some(lut) = frame.ggx_ltc_mat {
            self.prepare_half_float_lut(true, lut)
                .map_err(|e| format!("Prepare GGX LTC matrix: {e}"))?;
        }
        if let Some(lut) = frame.ggx_ltc_amp {
            self.prepare_half_float_lut(false, lut)
                .map_err(|e| format!("Prepare GGX LTC amplitude: {e}"))?;
        }
        if let Some(atlas) = frame.ies_atlas {
            self.prepare_ies_atlas(atlas)
                .map_err(|e| format!("Prepare IES atlas: {e}"))?;
        }
        self.prepare_post_process_texture(
            super::texture::EPostProcessTextureSlot::GradingLut,
            frame.color_grading_lut,
        )
        .map_err(|e| format!("Prepare color grading LUT: {e}"))?;
        self.prepare_post_process_texture(
            super::texture::EPostProcessTextureSlot::BloomDirtMask,
            frame.bloom_dirt_mask,
        )
        .map_err(|e| format!("Prepare bloom dirt mask: {e}"))?;
        self.prepare_post_process_texture(
            super::texture::EPostProcessTextureSlot::LensFlareBokeh,
            frame.lens_flare_bokeh,
        )
        .map_err(|e| format!("Prepare lens flare bokeh: {e}"))?;
        self.prepare_ambient_cubemaps(frame.ambient_cubemaps)
            .map_err(|e| format!("Prepare ambient cubemaps: {e}"))?;
        if let Some([_, _, _, _, x, y]) = frame.primary_view
            && x > 0
            && y > 0
            && x <= 16384
            && y <= 16384
        {
            eye_adaptation::FEyeAdaptationPass::configure(
                self,
                frame.eye_adaptation,
                [x, y],
                frame.base_pass.map_or(0., |p| p.clock[0]),
            )
            .map_err(|e| format!("Configure eye adaptation: {e}"))?;
        }
        if let Some(mut pass) = self.base_pass.take() {
            let scene_color = self.eye.linear_target().cloned();
            let result = pass.prepare(
                self,
                frame.base_pass,
                frame.additional_views,
                frame.primary_view.map(|v| [v[2], v[3]]),
                frame
                    .eye_adaptation
                    .map_or(1, |p| p.editor_primitive_samples),
                scene_color.clone(),
            );
            let result = result.and_then(|()| {
                pass.prepare_post_process(
                    self,
                    frame.ambient_cubemaps,
                    frame.post_process_materials,
                    scene_color.as_ref(),
                )
            });
            self.base_pass = Some(pass);
            result.map_err(|e| format!("Prepare native GBuffer: {e}"))?;
        } else if frame.base_pass.is_some()
            || frame.additional_views.iter().any(|v| v.base_pass.is_some())
        {
            return Err("GBuffer requires native engine shaders".into());
        }
        if let Some(mut pass) = self.wireframe.take() {
            let result = pass.prepare(self, frame.wireframes);
            self.wireframe = Some(pass);
            result.map_err(|e| format!("Wireframe setup: {e}"))?;
        } else if !frame.wireframes.is_empty() {
            return Err("Wireframe requires native simple element shaders".into());
        }
        // Keep the previous target valid only while every compute input is unchanged.
        let unchanged = self
            .stage_scene(frame.scene, frame.layout)
            .map_err(|e| format!("Stage scene: {e}"))?;
        let deferred = self
            .base_pass
            .as_ref()
            .and_then(base_pass::FBasePass::deferred)
            .is_some();
        let mut ray_changed = false;
        if let Some(mut pipeline) = self.ray_tracing.take() {
            let result = pipeline.prepare(self, &frame);
            self.ray_tracing = Some(pipeline);
            ray_changed = result.map_err(|e| format!("Prepare ray tracing: {e}"))?;
        }
        self.probe_resolution = frame.probe_resolution;
        let near_clip = frame.base_pass.map(|pass| pass.transform[3][2]);
        let retained_view = self.previous.take();
        let previous = retained_view
            .as_ref()
            .filter(|state| !frame.prev_transforms_reset && state.near_clip == near_clip);
        let screen_projection = frame.probe_history.filter(|_| {
            deferred
                && previous
                    .as_ref()
                    .is_some_and(|state| state.deferred && Some(state.rect) == frame.primary_view)
        });
        let previous = previous.filter(|state| {
            !frame.screen_probes
                || (state.probe_resolution == frame.probe_resolution
                    && state.probe_primitives == frame.layout.primitive_labels.len()
                    && state.probe_filter == frame.probe_filter
                    && state.probe_budget == frame.radiance_probe_budget)
        });
        let previous_projection = frame.probe_history.filter(|_| {
            deferred
                && frame.screen_probes
                && previous.as_ref().is_some_and(|state| {
                    state.deferred && state.probes && Some(state.rect) == frame.primary_view
                })
        });
        self.probe_history =
            previous_projection.filter(|history| !history.propagate_global_lighting_change);
        let reuse = !std::mem::take(&mut self.temporal_update)
            && !frame.radiance_cache.force_full_update
            && previous
                .as_ref()
                .is_some_and(|state| state.radiance_cache == frame.radiance_cache)
            && self.dump_path.is_none()
            && previous.as_ref().is_some_and(|state| {
                unchanged
                    && !ray_changed
                    && !self
                        .base_pass
                        .as_ref()
                        .is_some_and(|pass| pass.editor.changed)
                    && Some(state.rect) == frame.primary_view
                    && state.probes == frame.screen_probes
                    && state.exposure == frame.eye_adaptation
                    && state.fog == frame.fog
                    && state.reflections == frame.reflections
                    && state.deferred == deferred
            });
        self.stage_buffer(1, frame.slate)
            .map_err(|e| format!("Stage Slate: {e}"))?;
        if let Some([left, top, width, height, x, y]) = frame.primary_view {
            if width == 0
                || height == 0
                || left > w
                || top > h
                || width > w - left
                || height > h - top
                || x == 0
                || y == 0
                || x > 16384
                || y > 16384
            {
                return Err(format!(
                    "Invalid primary view {:?} for {w}x{h}",
                    frame.primary_view
                ));
            }
            volumetric_fog::FVolumetricFogPass::configure(
                self,
                frame.fog,
                [x, y],
                previous.as_ref().is_some_and(|p| p.deferred),
            )
            .map_err(|e| format!("Configure view fog: {e}"))?;

            self.reflections
                .configure(frame.reflections, [x, y])
                .map_err(|e| format!("Configure reflections: {e}"))?;
            reflections::FReflectionPass::prepare_feedback(
                self,
                frame.base_pass.map(|base| &base.card_capture),
            )
            .map_err(|e| format!("Configure surface feedback: {e}"))?;
            reflections::FReflectionPass::reserve_traces(self)
                .map_err(|e| format!("Reserve reflection traces: {e}"))?;
            if let Some(bytes) = self.reflections.missing_storage() {
                let resource = self
                    .allocate_buffer(
                        bytes,
                        D3D12_HEAP_TYPE_DEFAULT,
                        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    )
                    .map_err(|e| format!("Allocate reflection radiance: {e}"))?;

                let resolved = self
                    .allocate_buffer(
                        bytes,
                        D3D12_HEAP_TYPE_DEFAULT,
                        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    )
                    .map_err(|e| format!("Allocate reflection reconstruction: {e}"))?;
                let history_bytes = bytes
                    .checked_add(bytes / 2)
                    .ok_or("Reflection moments overflow")?;
                let history = || {
                    self.allocate_buffer(
                        history_bytes,
                        D3D12_HEAP_TYPE_DEFAULT,
                        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    )
                    .map_err(|e| format!("Allocate reflection history: {e}"))
                };
                self.reflections
                    .install(resource, resolved, [history()?, history()?], bytes);
            }
            self.reflections
                .reproject(screen_projection, self.view_frame_index);
            if (frame.screen_probes || self.reflections.active()) && deferred {
                let size = hzb::FHierarchicalZBuffer::storage([x, y])
                    .map_err(|e| format!("Depth hierarchy extent: {e}"))?;
                if self.depth_hierarchy.needs_storage(size) {
                    let storage = self
                        .allocate_buffer(
                            size,
                            D3D12_HEAP_TYPE_DEFAULT,
                            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                        )
                        .map_err(|e| format!("Allocate depth ranges: {e}"))?;
                    self.depth_hierarchy.install(storage, size);
                }
            }
            if frame.screen_probes {
                if deferred {
                    self.radiance_cache
                        .prepare(
                            &self.device,
                            FScreenProbeAtlas::new([x, y], frame.probe_resolution),
                        )
                        .map_err(|e| format!("Prepare probe cache: {e}"))?;
                    let extent = self
                        .radiance_cache
                        .temporary_extent(frame.radiance_cache, frame.radiance_probe_budget);
                    if self.radiance_cache.needs_temporary_atlas(extent) {
                        let texture = self
                            .create_probe_atlas(extent, DXGI_FORMAT_R11G11B10_FLOAT)
                            .map_err(|e| {
                                format!("Allocate compact probe filtering atlas {extent:?}: {e}")
                            })?;
                        self.radiance_cache.install_temporary_atlas(texture);
                    }
                    self.gather_temporal
                        .prepare(
                            &self.device,
                            [x, y],
                            frame.probe_filter,
                            frame.state_prev_view_info_is_read_only,
                        )
                        .map_err(|e| format!("Allocate integrated lighting: {e}"))?;
                }
                let size = FScreenProbeAtlas::new([x, y], frame.probe_resolution)
                    .history_bytes(frame.layout.primitive_labels.len())
                    .map_err(|e| format!("Size probe motion storage: {e}"))?;
                if self
                    .probes
                    .as_ref()
                    .is_none_or(|(_, capacity)| *capacity < size)
                {
                    let allocate = || {
                        self.allocate_buffer(
                            size,
                            D3D12_HEAP_TYPE_DEFAULT,
                            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                        )
                        .map_err(|e| format!("Allocate screen probes for {x}x{y}: {e}"))
                    };
                    let input = allocate().map_err(|e| format!("Create probe capture: {e}"))?;
                    let output = allocate().map_err(|e| format!("Create filter scratch: {e}"))?;
                    let history = allocate().map_err(|e| format!("Create probe history: {e}"))?;
                    self.probe_history = None;
                    self.probes = Some(([input, output, history], size));
                }
                if frame.state_prev_view_info_is_read_only
                    && !reuse
                    && self
                        .probe_filter_scratch
                        .as_ref()
                        .is_none_or(|(_, cap)| *cap < size)
                {
                    let scratch = self
                        .allocate_buffer(
                            size,
                            D3D12_HEAP_TYPE_DEFAULT,
                            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                        )
                        .map_err(|e| format!("Allocate read-only probe filter for {x}x{y}: {e}"))?;
                    self.probe_filter_scratch = Some((scratch, size));
                }
            }
            if !reuse && deferred {
                let track = (frame.screen_probes
                    || frame
                        .reflections
                        .is_some_and(|p| p.world_trace_distance > 0.))
                    && self.eye.linear_target().is_some();
                screen_tracing::FScreenTraceHistory::configure(
                    self,
                    [x, y],
                    track,
                    screen_projection
                        .is_some_and(|history| !history.propagate_global_lighting_change),
                    frame.state_prev_view_info_is_read_only,
                )
                .map_err(|e| format!("Configure previous scene: {e}"))?;
            }
            self.reflections
                .use_history(self.screen_history.available());
            let bytes = (x as usize * y as usize * 8).max(if frame.eye_adaptation.is_some() {
                render_target::FSceneTextures::output_pitch(width) as usize * height as usize
            } else {
                0
            });
            if self
                .primary
                .as_ref()
                .is_none_or(|(_, capacity)| *capacity < bytes)
            {
                let buffer = self
                    .allocate_buffer(
                        bytes,
                        D3D12_HEAP_TYPE_DEFAULT,
                        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    )
                    .map_err(|e| format!("Allocate {x}x{y} primary scene: {e}"))?;
                self.primary = Some((buffer, bytes));
            }
        }
        let result = self
            .present(
                frame.vertices.constants(),
                None,
                frame.capture,
                frame.primary_view.map(|rect| (rect, reuse)),
                Some(&frame),
            )
            .map_err(|e| format!("Scene submission failed: {e}"))?;
        if let Some(pass) = &mut self.base_pass {
            pass.complete();
        }
        if !reuse {
            self.radiance_cache.complete(
                deferred && frame.screen_probes && frame.primary_view.is_some(),
                frame.state_prev_view_info_is_read_only,
            );
        }
        for buffer in self.uploads.iter_mut().flatten() {
            buffer.complete();
        }
        self.eye.complete();
        if let Some(pipeline) = &mut self.ray_tracing {
            pipeline.complete();
        }
        if !reuse && deferred && frame.primary_view.is_some() && self.reflections.active() {
            self.reflections
                .complete_feedback(frame.base_pass)
                .map_err(|e| format!("Publish completed card requests: {e}"))?;
            self.reflections
                .complete(frame.state_prev_view_info_is_read_only);
        }
        if !reuse
            && frame.primary_view.is_some()
            && frame.screen_probes
            && !frame.state_prev_view_info_is_read_only
        {
            let (atlases, _) = self
                .probes
                .as_mut()
                .ok_or("Missing completed probe atlas")?;
            // Reproject the final filtered directions, leaving raw traces available for capture.
            atlases.swap(1, 2);
            if deferred {
                self.gather_temporal.complete();
            }
        }
        if !reuse && deferred {
            self.fog.complete();
            self.screen_history.complete();
        }
        if frame.state_prev_view_info_is_read_only {
            self.previous = retained_view;
            self.temporal_update |= !reuse;
            return Ok(result);
        }
        self.previous = frame.primary_view.map(|rect| FPrimaryViewState {
            near_clip,
            rect,
            probes: frame.screen_probes,
            probe_filter: frame.probe_filter,
            probe_primitives: frame.layout.primitive_labels.len(),
            probe_budget: frame.radiance_probe_budget,
            radiance_cache: frame.radiance_cache,
            probe_resolution: frame.probe_resolution,
            reflections: frame.reflections,
            exposure: frame.eye_adaptation,
            fog: frame.fog,
            deferred,
        });
        Ok(result)
    }
}

impl FD3D12DynamicRHI {
    /// Run the external floating-point visibility clear on the current swap chain.
    pub fn clear_visibility(
        &mut self,
        value: f32,
        capture: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        if !value.is_finite() {
            return Err("Non-finite visibility value".into());
        }
        let geometry = render_core::vertex::FVertexFactory::fullscreen();
        self.present(geometry.constants(), Some(value), capture, None, None)
            .map_err(|e| format!("Visibility clear failed: {e}"))
    }

    /// Submit a fullscreen pass and optionally return a tightly packed BGRA readback.
    fn present(
        &mut self,
        vertices: [u32; 6],
        clear: Option<f32>,
        capture: bool,
        primary: Option<([u32; 6], bool)>,
        frame: Option<&FRHIFrame<'_>>,
    ) -> Result<Option<Vec<u8>>, String> {
        let additional_views = frame.map_or(&[][..], |f| f.additional_views);
        let screen_probes = frame.is_some_and(|f| f.screen_probes);
        self.timings = None;
        let mut queries = if capture || self.profile_gpu {
            Some(match self.query_heap.take() {
                Some(mut heap) => {
                    heap.reset();
                    heap
                }
                None => query::FD3D12QueryHeap::new(self)
                    .map_err(|e| format!("Prepare frame profiling: {e}"))?,
            })
        } else {
            None
        };
        let (w, h) = self.size;
        let pipeline = if clear.is_some() {
            self.visibility_clear
                .as_ref()
                .ok_or("No external visibility shader configured")?
        } else {
            &self.pipeline
        };
        let pitch = (w * 4).next_multiple_of(256);
        let readback = if capture {
            Some(
                self.buffer((pitch * h) as usize, D3D12_HEAP_TYPE_READBACK)
                    .map_err(|e| format!("Readback allocation failed: {e}"))?,
            )
        } else {
            None
        };
        #[allow(unsafe_code)]
        // SAFETY: The heap, command allocator and backbuffer are retained through the fence below.
        let (target, allocator, list) = unsafe {
            let target = self
                .chain
                .current()
                .map_err(|e| format!("Viewport target: {e}"))?;
            let allocator: ID3D12CommandAllocator = self
                .device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .map_err(|e| format!("Command allocator failed: {e}"))?;
            let list: ID3D12GraphicsCommandList = self
                .device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, pipeline)
                .map_err(|e| format!("Command list failed: {e}"))?;
            (target, allocator, list)
        };
        let recording = commands::FD3D12CommandList::recording(list);
        let list = recording.encoder();

        let path = self.dump_path.take();
        let mut dump =
            dump_gpu::FDump::new(self, list, path).map_err(|e| format!("Start GPU dump: {e}"))?;
        let validating = std::mem::take(&mut self.sample_histories);
        let mut stamp = || {
            if let Some(q) = &mut queries {
                q.stamp(list);
            }
        };
        stamp();
        let (primary, reuse) = primary.unzip();
        let reuse = reuse.unwrap_or_default();
        let external = frame.map_or(&[][..], |f| f.layout.external_images.as_slice());
        let gpu_optics = self.optical_pipelines.as_ref().filter(|_| {
            primary.is_some()
                && !reuse
                && clear.is_none()
                && self.atmosphere_luts[0].is_some()
                && self
                    .base_pass
                    .as_ref()
                    .and_then(base_pass::FBasePass::deferred)
                    .is_some()
        });
        let imported;
        let external = if gpu_optics.is_some() && dump.active() {
            imported = external
                .iter()
                .filter(|image| !texture::FAtmosphereLut::NAMES.contains(&image.name))
                .cloned()
                .collect::<Vec<_>>();
            imported.as_slice()
        } else {
            external
        };
        dump.begin_upload(external);
        if clear.is_none() {
            if let Some(pass) = &self.base_pass {
                pass.upload_geometry(list);
            }
            for (i, buffer) in self.uploads.iter().enumerate().skip(usize::from(reuse)) {
                buffer
                    .as_ref()
                    .ok_or_else(|| format!("Missing shader buffer {i}"))?
                    .copy_to_device(list);
            }
        }
        stamp();
        dump.end();
        if dump.active() && clear.is_none() {
            if let Some(noise) = self
                .blue_noise
                .as_ref()
                .filter(|_| frame.is_some_and(|f| f.blue_noise.is_some()))
            {
                dump.texture(
                    "BlueNoiseVec2",
                    &noise.resource,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                )
                .map_err(|e| format!("Dump sampled vector noise: {e}"))?;
            }
            if let Some(table) = self
                .preintegrated_gf
                .as_ref()
                .filter(|_| frame.is_some_and(|f| f.preintegrated_gf.is_some()))
            {
                dump.texture(
                    "PreintegratedGF",
                    &table.resource,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                )
                .map_err(|e| format!("Dump BRDF lookup: {e}"))?;
            }
            for (i, name, format, extent) in [
                (0, "Scene", "SceneParameters", [0, 0]),
                (1, "SlateElements", "PF_B8G8R8A8", [w, h]),
            ] {
                let upload = self.uploads[i].as_ref().ok_or("Missing GPU input")?;
                dump.upload(name, &upload.device, format, extent, upload.has_writes())
                    .map_err(|e| format!("Dump {name}: {e}"))?;
            }
        }
        let inline = self
            .ray_tracing
            .as_ref()
            .filter(|p| p.active() && primary.is_some() && !reuse);
        let hardware = inline.is_some();
        let building = inline.is_some_and(|p| p.building());
        if let Some(pipeline) = inline {
            let event = if building {
                "Scene/RayTracing/BuildAccelerationStructures"
            } else {
                "Scene/RayTracing/BindAccelerationStructures"
            };
            dump.begin(event, &["Scene"]);
            pipeline
                .record(list, &mut dump)
                .map_err(|e| format!("Submit ray tracing builds: {e}"))?;
            dump.end();
        }
        let mut dimensions = [0u32; 8];
        dimensions[..6].copy_from_slice(&primary.unwrap_or_default());
        let mut source = 0;
        if let Some([_, _, _, _, x, y]) = primary {
            let (buffer, _) = self.primary.as_ref().ok_or("Missing primary buffer")?;
            #[allow(unsafe_code)]
            // SAFETY: The retained primary buffer remains allocated through presentation.
            unsafe {
                source = buffer.GetGPUVirtualAddress();
            }
            if reuse {
                Self::transition(
                    list,
                    buffer,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                );
            } else {
                let scene = self.uploads[0].as_ref().ok_or("Missing compute scene")?;
                Self::transition(
                    list,
                    buffer,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                );
                use render_core::render_graph_allocator::{FRenderFrameSnapshot, GameThreadToken};
                use rhi::ERHIScenePass as Pass;
                let deferred = self.base_pass.as_ref().and_then(|pass| pass.deferred());
                let build = frame
                    .ok_or("No renderer for primary view")?
                    .build_scene_graph;
                let snapshot = GameThreadToken::scope(|token| {
                    FRenderFrameSnapshot::capture(
                        token,
                        rhi::FRHISceneGraph {
                            extent: [x, y],
                            deferred: deferred.is_some(),
                            shadow_extent: deferred
                                .and_then(|t| t.shadow.as_ref().map(|shadow| shadow.size)),
                            screen_probes,
                            reflections: self.reflections.active(),
                            dump: dump.active(),
                        },
                    )
                });
                let mut history = None;
                let mut screen_history = None;
                let mut lighting = None;
                let projection = self
                    .probe_history
                    .map(|history| history.clip_to_prev_clip)
                    .unwrap_or_default()
                    .for_frame(self.probe_history.is_some(), self.view_frame_index);
                let rows = &projection.rows;
                let sky_view = self
                    .sky_view_pipeline
                    .as_ref()
                    .filter(|_| self.atmosphere_luts[0].is_some());
                let record = |context: render_core::render_graph_pass::FRDGPassContext<'_>,
                              command: Pass|
                 -> Result<(), String> {
                    dump.graph_pass("Scene", &context);
                    #[allow(unsafe_code)]
                    // SAFETY: All referenced scene resources and root tables are retained through the frame fence.
                    unsafe {
                        match command {
                            Pass::ShadowDepth => {
                                list.SetPipelineState(&self.primary_pipeline);
                                list.SetComputeRootSignature(&self.root);
                                list.SetComputeRootShaderResourceView(
                                    0,
                                    scene.device.GetGPUVirtualAddress(),
                                );
                                if let Some(pass) = self.base_pass.as_ref() {
                                    dump.begin("Scene/ShadowDepths", &["Scene"]);
                                    pass.render_shadow_depths(list)
                                        .map_err(|e| format!("Rasterize shadow depth: {e}"))?;
                                    dump.end();
                                    if let Some(shadow) =
                                        pass.deferred().and_then(|t| t.shadow.as_ref())
                                    {
                                        dump.texture(
                                            "ShadowDepthAtlas",
                                            &shadow.resource,
                                            D3D12_RESOURCE_STATE_DEPTH_WRITE,
                                        )
                                        .map_err(|e| format!("Dump shadow maps: {e}"))?;
                                    }
                                }
                                stamp();
                            }
                            Pass::BasePass => {
                                if let Some(pass) = self.base_pass.as_ref()
                                    && let Some(textures) = deferred
                                {
                                    dimensions[2..4].copy_from_slice(&[x, y]);

                                    textures.set_sky_history(&self.device, self.eye.sky_history());
                                    textures
                                        .set_atmosphere_luts(&self.device, &self.atmosphere_luts);
                                    pass.bind_card_tables(&self.device, &scene.device).map_err(
                                        |e| format!("Set surface cache descriptors: {e}"),
                                    )?;
                                    pass.record_deferred(list, &mut dump)
                                        .map_err(|e| format!("Rasterize primary GBuffer: {e}"))?;
                                    textures.transition_deferred(list, true);
                                    if let Some(pipelines) = gpu_optics {
                                        list.SetComputeRootSignature(&self.deferred_root);
                                        list.SetComputeRootShaderResourceView(
                                            0,
                                            scene.device.GetGPUVirtualAddress(),
                                        );
                                        textures.sample_deferred(list);
                                        texture::FAtmosphereLut::record(
                                            list,
                                            &self.atmosphere_luts,
                                            pipelines,
                                            &mut dump,
                                        )
                                        .map_err(|e| {
                                            format!("Integrate atmospheric transfer: {e}")
                                        })?;
                                    }
                                }
                                stamp();
                                history = if deferred.is_some() {
                                    self.eye
                                        .prepare_history(list, &mut dump)
                                        .map_err(|e| format!("Prepare lighting history: {e}"))?
                                } else {
                                    None
                                };
                                screen_history = if deferred.is_some() {
                                    self.screen_history
                                        .begin(list, &mut dump)
                                        .map_err(|e| format!("Import screen trace history: {e}"))?
                                } else {
                                    None
                                };
                            }
                            Pass::Hzb => {
                                let textures = deferred.ok_or("Missing HZB depth source")?;
                                if screen_probes {
                                    let grid =
                                        FScreenProbeAtlas::new([x, y], self.probe_resolution);
                                    dimensions[6] = self.probe_resolution.spacing();
                                    dimensions[7] = grid.filter_flags(false);
                                }
                                list.SetComputeRootSignature(&self.deferred_root);
                                list.SetComputeRootShaderResourceView(
                                    0,
                                    scene.device.GetGPUVirtualAddress(),
                                );
                                textures.sample_deferred(list);
                                self.depth_hierarchy
                                    .record(list, &dimensions, &mut dump)
                                    .map_err(|e| format!("Build depth hierarchy: {e}"))?;
                            }
                            Pass::ScreenProbeGather => {
                                if screen_probes {
                                    let (pair, _) =
                                        self.probes.as_ref().ok_or("No allocated probe atlas")?;
                                    let atlas = &pair[0];
                                    let grid =
                                        FScreenProbeAtlas::new([x, y], self.probe_resolution);
                                    let [groups_x, groups_y] = grid.dispatch(deferred.is_some());
                                    dimensions[6] = self.probe_resolution.spacing();
                                    dimensions[7] = grid.filter_flags(false);
                                    Self::transition(
                                        list,
                                        &pair[2],
                                        D3D12_RESOURCE_STATE_COMMON,
                                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                                    );
                                    Self::transition(
                                        list,
                                        atlas,
                                        D3D12_RESOURCE_STATE_COMMON,
                                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                                    );
                                    if let Some(textures) = deferred {
                                        list.SetComputeRootShaderResourceView(
                                            8,
                                            history.unwrap_or(scene.device.GetGPUVirtualAddress()),
                                        );
                                        list.SetComputeRoot32BitConstant(
                                            14,
                                            u32::from(history.is_some()),
                                            9,
                                        );

                                        list.SetComputeRootShaderResourceView(
                                            11,
                                            pair[2].GetGPUVirtualAddress(),
                                        );
                                        list.SetComputeRoot32BitConstants(
                                            12,
                                            16,
                                            rows.as_ptr().cast(),
                                            0,
                                        );
                                        if let Some(pipeline) =
                                            inline.and_then(|p| p.card_direct_lighting.as_ref())
                                            && let Some(base) = self.base_pass.as_ref()
                                        {
                                            let traversal = frame
                                                .map(|f| f.radiance_cache.traversal)
                                                .unwrap_or_default();
                                            base.light_cards(list, pipeline, traversal, &mut dump)
                                                .map_err(|e| {
                                                    format!("Update Lumen direct lighting: {e}")
                                                })?;
                                        }
                                        let capture_pipeline =
                                            self.sky_view_pipeline.as_ref().filter(|_| {
                                                self.atmosphere_luts[0].is_some()
                                                    && (self
                                                        .probe_history
                                                        .is_none_or(|h| h.recapture_sky)
                                                        || dump.active())
                                            });
                                        if let Some(pipeline) = capture_pipeline {
                                            textures
                                                .render_sky_view(list, pipeline, true, &mut dump)
                                                .map_err(|e| {
                                                    format!("Prepare sky light capture: {e}")
                                                })?;
                                        }
                                        self.radiance_cache
                                            .record(
                                                list,
                                                inline.map(|p| &p.radiance_cache),
                                                dimensions,
                                                grid,
                                                radiance_cache::FTraceSchedule {
                                                    device: &self.device,
                                                    projection: rows,
                                                    textures,
                                                    radiosity: self.base_pass.as_ref().zip(
                                                        inline.and_then(|p| p.radiosity.as_ref()),
                                                    ),
                                                    max_trace_distance: frame
                                                        .and_then(|f| f.base_pass)
                                                        .map(|base| {
                                                            base.card_capture
                                                                .radiosity
                                                                .max_trace_distance
                                                        })
                                                        .filter(|&distance| distance > 0.)
                                                        .unwrap_or(20000.),
                                                    capture_sky: self
                                                        .probe_history
                                                        .is_none_or(|h| h.recapture_sky),
                                                    parameters: frame
                                                        .map(|f| f.radiance_cache)
                                                        .unwrap_or_default(),
                                                    budget: frame
                                                        .map_or(0, |f| f.radiance_probe_budget),
                                                },
                                                &mut dump,
                                            )
                                            .map_err(|e| format!("Update radiance cache: {e}"))?;
                                        if capture_pipeline.is_some() {
                                            textures.finish_sky_view(list);
                                        }
                                        list.SetComputeRootShaderResourceView(
                                            1,
                                            screen_history
                                                .unwrap_or(scene.device.GetGPUVirtualAddress()),
                                        );
                                        let trace = frame
                                            .map(|f| f.probe_filter.screen_trace)
                                            .unwrap_or_default();
                                        let projection=screen_probe::FScreenProbeTraceScreenTexturesParameters::new(*rows, trace);
                                        list.SetComputeRoot32BitConstants(
                                            12,
                                            16,
                                            projection.bytes().as_ptr().cast(),
                                            0,
                                        );
                                        list.SetComputeRoot32BitConstant(
                                            14,
                                            trace.relative_speed_threshold,
                                            8,
                                        );
                                        list.SetComputeRoot32BitConstant(
                                            14,
                                            trace.for_history(screen_history.is_some()),
                                            11,
                                        );
                                        let primitives =
                                            frame.map_or(0, |f| f.layout.primitive_labels.len());
                                        dimensions[7] |= (primitives.min(0x7fffff) as u32) << 9;
                                        list.SetPipelineState(
                                            inline.map_or(&self.deferred_probe_pipeline, |p| {
                                                &p.probes
                                            }),
                                        );
                                    } else {
                                        list.SetPipelineState(&self.probe_pipeline);
                                    }

                                    list.SetComputeRoot32BitConstants(
                                        4,
                                        8,
                                        dimensions.as_ptr().cast(),
                                        0,
                                    );
                                    list.SetComputeRootUnorderedAccessView(
                                        5,
                                        atlas.GetGPUVirtualAddress(),
                                    );
                                    dump.begin(
                                        "Scene/Lumen/ScreenProbeGather/TraceScreenProbes",
                                        &[
                                            "PreviousSceneColor",
                                            "StochasticLighting.DepthHistory",
                                            "PreviousEyeAdaptationBuffer",
                                            "Lumen.RadianceCache.FinalRadianceAtlas",
                                            "Lumen.RadianceCache.DepthProbeAtlasTexture",
                                            "SkyLight.FilteredMip1",
                                            "SkyLight.FilteredMip2",
                                            "SkyLight.FilteredMip3",
                                            "SkyLight.FilteredMip4",
                                            "AdaptiveScreenProbeData",
                                            "ScreenTileAdaptiveProbeHeader",
                                            "HZB",
                                            "GBufferA",
                                            "PrimitiveId",
                                            "Lumen.SceneFinalLighting",
                                            "Lumen.SceneDepth",
                                            "Lumen.Cards",
                                            "Lumen.MeshCards",
                                            "Lumen.PageTable",
                                            "Lumen.PrimitiveInstanceOffsets",
                                            "Lumen.SceneInstanceIndexToMeshCardsIndexBuffer",
                                            "GBufferB",
                                            "GBufferC",
                                            "SceneDepth",
                                            "ShadowDepthAtlas",
                                            "Emissive",
                                        ],
                                    );
                                    list.Dispatch(groups_x, groups_y, 1);
                                    if deferred.is_some() {
                                        list.SetComputeRoot32BitConstants(
                                            12,
                                            16,
                                            rows.as_ptr().cast(),
                                            0,
                                        );
                                        list.SetComputeRoot32BitConstant(14, 0, 8);
                                        list.SetComputeRoot32BitConstant(
                                            14,
                                            u32::from(screen_history.is_some()),
                                            11,
                                        );
                                        list.SetComputeRoot32BitConstant(14, 0, 10);
                                    }
                                    dump.end();
                                    dump.probes(
                                        "ScreenProbeTrace",
                                        atlas,
                                        if deferred.is_some() {
                                            "ProbeRays"
                                        } else {
                                            "ProbeFilter"
                                        },
                                        grid,
                                    )
                                    .map_err(|e| format!("Dump probe rays: {e}"))?;
                                    Self::transition(
                                        list,
                                        atlas,
                                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                                    );
                                    stamp();
                                    // Keep the trace signature and its exposure and blue-noise bindings alive.
                                    list.SetPipelineState(if deferred.is_some() {
                                        &self.deferred_filter_pipeline
                                    } else {
                                        &self.filter_pipeline
                                    });
                                    let history_frames = if deferred.is_some() {
                                        list.SetComputeRootShaderResourceView(
                                            11,
                                            atlas.GetGPUVirtualAddress(),
                                        );
                                        self.gather_temporal
                                            .bind_probe_history(list, self.probe_history.is_some())
                                            .map_err(|e| {
                                                format!("Bind spatial filter history: {e}")
                                            })?
                                    } else {
                                        0
                                    };
                                    let borrowed =
                                        frame.is_some_and(|f| f.state_prev_view_info_is_read_only);
                                    let scratch = if borrowed {
                                        &self
                                            .probe_filter_scratch
                                            .as_ref()
                                            .ok_or("Missing temporary probe filter target")?
                                            .0
                                    } else {
                                        &pair[2]
                                    };
                                    let stages = [&pair[0], scratch, &pair[1], scratch, &pair[1]];
                                    for (pass, targets) in stages.windows(2).enumerate() {
                                        let read = targets[0];
                                        let write = targets[1];
                                        let before = if pass == 1 || (borrowed && pass == 0) {
                                            D3D12_RESOURCE_STATE_COMMON
                                        } else {
                                            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
                                        };
                                        Self::transition(
                                            list,
                                            write,
                                            before,
                                            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                                        );
                                        dimensions[7] = grid.filter_flags(pass == 3)
                                            | (u32::from(pass == 0) << 9)
                                            | (u32::from(deferred.is_some()) << 10)
                                            | ((self.view_frame_index & 7) << 12)
                                            | ((pass as u32) << 16)
                                            | (history_frames << 24);
                                        list.SetComputeRoot32BitConstants(
                                            4,
                                            8,
                                            dimensions.as_ptr().cast(),
                                            0,
                                        );
                                        list.SetComputeRootShaderResourceView(
                                            6,
                                            read.GetGPUVirtualAddress(),
                                        );
                                        list.SetComputeRootUnorderedAccessView(
                                            5,
                                            write.GetGPUVirtualAddress(),
                                        );
                                        let names = [
                                            "ScreenProbeTrace",
                                            "ScreenProbeRadiance",
                                            "SpatialFilter0",
                                            "SpatialFilter1",
                                            "ScreenProbeIrradiance",
                                        ];
                                        let mut inputs = [
                                            names[pass],
                                            "PreviousEyeAdaptationBuffer",
                                            "BlueNoiseVec2",
                                            "ScreenProbeSurfaceLighting",
                                            "ScreenProbeHitPrimitive",
                                            "RayInfosForTracing",
                                            "ScreenProbeTrace",
                                        ];
                                        if pass == 0 && history_frames != 0 {
                                            inputs[3..].copy_from_slice(&[
                                                "PreviousGatherHistory",
                                                "PreviousGatherHistoryDepth",
                                                "PreviousGatherHistoryNormal",
                                                "SceneDepth",
                                            ]);
                                        }
                                        dump.begin(
                                            [
                                                "Scene/Lumen/ScreenProbeGather/CompositeTraces",
                                                "Scene/Lumen/ScreenProbeGather/Filter0",
                                                "Scene/Lumen/ScreenProbeGather/Filter1",
                                                "Scene/Lumen/ScreenProbeGather/Integrate",
                                            ][pass],
                                            &inputs[..if deferred.is_none() {
                                                1
                                            } else if pass == 3
                                                || (pass == 0 && history_frames != 0)
                                            {
                                                inputs.len()
                                            } else {
                                                3
                                            }],
                                        );
                                        list.Dispatch(groups_x, groups_y, 1);
                                        dump.end();
                                        if pass == 0 && history_frames != 0 {
                                            self.gather_temporal
                                                .finish_probe_history(list)
                                                .map_err(|e| {
                                                    format!("Release spatial filter history: {e}")
                                                })?;
                                            list.SetComputeRootShaderResourceView(
                                                11,
                                                atlas.GetGPUVirtualAddress(),
                                            );
                                        }
                                        dump.probes(
                                            names[pass + 1],
                                            write,
                                            if pass == 3 { "ProbeSH" } else { "ProbeFilter" },
                                            grid,
                                        )
                                        .map_err(|e| {
                                            format!("Capture probe filter pass {pass}: {e}")
                                        })?;
                                        Self::transition(
                                            list,
                                            write,
                                            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                                            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                                        );
                                    }
                                    dimensions[7] = grid.filter_flags(false)
                                        | frame.map_or(0, |f| f.probe_filter.flags());
                                    if deferred.is_none() {
                                        list.SetComputeRootShaderResourceView(
                                            6,
                                            pair[1].GetGPUVirtualAddress(),
                                        );
                                        list.SetPipelineState(&self.primary_pipeline);
                                    }
                                } else {
                                    stamp();
                                    list.SetComputeRootShaderResourceView(
                                        6,
                                        scene.device.GetGPUVirtualAddress(),
                                    );
                                }
                                list.SetComputeRoot32BitConstants(
                                    4,
                                    8,
                                    dimensions.as_ptr().cast(),
                                    0,
                                );
                                stamp();
                            }
                            Pass::DeferredLighting => {
                                let textures = deferred.ok_or("Missing deferred targets")?;
                                if !screen_probes {
                                    stamp();
                                    list.SetComputeRoot32BitConstants(
                                        4,
                                        8,
                                        dimensions.as_ptr().cast(),
                                        0,
                                    );
                                    stamp();
                                }
                                list.SetPipelineState(&self.deferred_pipeline);
                                list.SetComputeRootSignature(&self.deferred_root);
                                list.SetComputeRoot32BitConstants(12, 16, rows.as_ptr().cast(), 0);
                                let scene_address = scene.device.GetGPUVirtualAddress();
                                list.SetComputeRootShaderResourceView(0, scene_address);
                                list.SetComputeRoot32BitConstants(
                                    4,
                                    8,
                                    dimensions.as_ptr().cast(),
                                    0,
                                );
                                let input = if screen_probes {
                                    self.probes
                                        .as_ref()
                                        .ok_or("Missing filtered probe atlas")?
                                        .0[1]
                                        .GetGPUVirtualAddress()
                                } else {
                                    scene_address
                                };
                                list.SetComputeRootShaderResourceView(6, input);
                                textures.sample_deferred(list);
                                if let Some(pipeline) = sky_view {
                                    textures
                                        .render_sky_view(list, pipeline, false, &mut dump)
                                        .map_err(|e| format!("Compute sky view: {e}"))?;
                                    list.SetPipelineState(&self.deferred_pipeline);
                                }
                                let exposure_input = history.unwrap_or(scene_address);
                                list.SetComputeRootShaderResourceView(8, exposure_input);
                                let linear = self
                                    .eye
                                    .begin(list, source)
                                    .map_err(|e| format!("Prepare exposure: {e}"))?;
                                let lighting_target = self
                                    .reflections
                                    .begin(list, linear)
                                    .map_err(|e| format!("Begin linear lighting: {e}"))?;
                                if screen_probes {
                                    let filter = frame
                                        .ok_or("Missing probe view for occlusion")?
                                        .probe_filter;
                                    // Integrate rough specular with the view and scalability thresholds.
                                    list.SetComputeRoot32BitConstants(
                                        14,
                                        3,
                                        filter.rough_specular_constants.as_ptr().cast(),
                                        1,
                                    );
                                    // The gather owns words four through seven until the reflection pass.
                                    list.SetComputeRoot32BitConstants(
                                        14,
                                        4,
                                        filter.occlusion_constants.as_ptr().cast(),
                                        4,
                                    );
                                }
                                if dump.active() && screen_probes {
                                    list.SetComputeRootUnorderedAccessView(5, source);
                                    for (mode, name, event) in [
                                        (
                                            2,
                                            "DiffuseIndirect",
                                            "Scene/Lumen/ScreenProbeGather/DiffuseIndirect",
                                        ),
                                        (
                                            3,
                                            "RoughSpecularIndirect",
                                            "Scene/Lumen/ScreenProbeGather/RoughSpecularIndirect",
                                        ),
                                        (
                                            4,
                                            "DirectLighting",
                                            "Scene/DeferredLighting/DirectLighting",
                                        ),
                                        (
                                            5,
                                            "ScreenProbeInterpolationWeights",
                                            "Scene/Lumen/ScreenProbeGather/InterpolationWeights",
                                        ),
                                    ] {
                                        list.SetComputeRoot32BitConstant(14, mode, 11);
                                        dump.begin(
                                            event,
                                            if mode == 4 {
                                                &[
                                                    "Scene",
                                                    "SceneDepth",
                                                    "GBufferA",
                                                    "GBufferB",
                                                    "GBufferC",
                                                    "GBufferD",
                                                    "PrimitiveId",
                                                    "ShadowDepthAtlas",
                                                ]
                                            } else {
                                                &[
                                                    "SceneDepth",
                                                    "GBufferA",
                                                    "GBufferB",
                                                    "PreviousEyeAdaptationBuffer",
                                                    "ScreenProbeIrradiance",
                                                    "BlueNoiseVec2",
                                                ]
                                            },
                                        );
                                        list.Dispatch(x.div_ceil(8), y.div_ceil(8), 1);
                                        dump.end();
                                        dump.buffer(name, buffer, "PF_FloatRGBA", [x, y])
                                            .map_err(|e| format!("Dump {name}: {e}"))?;
                                    }
                                    list.SetComputeRoot32BitConstant(14, 0, 11);
                                }
                                if screen_probes {
                                    self.gather_temporal
                                        .record(
                                            list,
                                            dimensions,
                                            self.probe_history.is_some(),
                                            &mut dump,
                                        )
                                        .map_err(|e| {
                                            format!("Resolve screen probe lighting: {e}")
                                        })?;
                                    list.SetComputeRootShaderResourceView(
                                        1,
                                        screen_history.unwrap_or(scene_address),
                                    );
                                    list.SetPipelineState(&self.deferred_pipeline);
                                    list.SetComputeRoot32BitConstants(
                                        4,
                                        8,
                                        dimensions.as_ptr().cast(),
                                        0,
                                    );
                                }
                                list.SetComputeRootUnorderedAccessView(5, lighting_target);
                                dump.begin(
                                    "Scene/DeferredLighting",
                                    &[
                                        "GBufferA",
                                        "PrimitiveId",
                                        "GBufferB",
                                        "GBufferC",
                                        "GBufferD",
                                        "SceneDepth",
                                        "ShadowDepthAtlas",
                                        "DiffuseIndirectHistory",
                                        "RoughSpecularIndirectHistory",
                                        "ScreenSpaceBentNormalHistory",
                                        "Emissive",
                                        "PreintegratedGF",
                                        "PreviousEyeAdaptationBuffer",
                                        "BlueNoiseVec2",
                                        "SkyAtmosphere.SkyViewLut",
                                    ],
                                );
                                list.Dispatch(x.div_ceil(8), y.div_ceil(8), 1);
                                dump.end();
                                if screen_probes {
                                    self.gather_temporal
                                        .finish(list)
                                        .map_err(|e| format!("Finish gather history: {e}"))?;
                                }
                                if !self.reflections.active() {
                                    dump.buffer(
                                        "DeferredLighting",
                                        self.eye.linear_target().unwrap_or(buffer),
                                        "PF_FloatRGBA",
                                        [x, y],
                                    )
                                    .map_err(|e| format!("Dump lighting: {e}"))?;
                                }
                                lighting = Some((scene_address, linear, input, exposure_input));
                                stamp();
                            }
                            Pass::Reflections => {
                                let (scene_address, linear, input, exposure_input) =
                                    lighting.ok_or("Reflections require deferred lighting")?;
                                self.depth_hierarchy
                                    .bind(list)
                                    .map_err(|e| format!("Reflection trace inputs: {e}"))?;
                                list.SetComputeRootShaderResourceView(
                                    1,
                                    screen_history.unwrap_or(scene_address),
                                );
                                list.SetComputeRoot32BitConstant(
                                    14,
                                    u32::from(screen_history.is_some()),
                                    11,
                                );
                                self.reflections
                                    .resolve(
                                        list,
                                        linear,
                                        input,
                                        exposure_input,
                                        inline.map(|p| &p.reflections),
                                        &mut dump,
                                    )
                                    .map_err(|e| format!("Resolve linear radiance: {e}"))?;
                                self.eye.bind_parameters(list);
                            }
                            Pass::Fog => {
                                stamp();
                                if let (Some(f), Some(tex)) = (frame, deferred) {
                                    self.eye
                                        .composite_ambient_cubemaps(
                                            list,
                                            tex,
                                            f.ambient_cubemaps,
                                            scene.device.GetGPUVirtualAddress(),
                                            &dimensions,
                                            &mut dump,
                                        )
                                        .map_err(|e| format!("Composite ambient cubemaps: {e}"))?;
                                }
                                let (_, _, _, exposure_input) =
                                    lighting.ok_or("Fog requires deferred lighting")?;
                                self.fog
                                    .apply(
                                        list,
                                        &mut self.exposure_allocator,
                                        self.eye.linear_target(),
                                        exposure_input,
                                        &mut dump,
                                    )
                                    .map_err(|e| format!("Compose view fog: {e}"))?;
                                if frame
                                    .is_some_and(|f| f.fog.is_some_and(|fog| fog.volume.is_some()))
                                {
                                    self.eye.bind_parameters(list);
                                }
                                self.screen_history
                                    .store(list, self.eye.linear_target(), &mut dump)
                                    .map_err(|e| format!("Store screen trace history: {e}"))?;
                            }
                            Pass::Translucency => {
                                if let Some(pass) = self.base_pass.as_ref() {
                                    pass.record_translucency(
                                        list,
                                        self.eye.linear_target(),
                                        &mut dump,
                                    )
                                    .map_err(|e| format!("Rasterize translucent surfaces: {e}"))?;
                                }
                                self.eye.bind_parameters(list);
                            }
                            Pass::PostProcessing => {
                                let frame = eye_adaptation::FPostProcessFrame {
                                    textures: deferred.ok_or("Missing post-process targets")?,
                                    base_pass: self.base_pass.as_ref(),
                                    scene_address: scene.device.GetGPUVirtualAddress(),
                                    dimensions: &dimensions,
                                    frame_index: self.view_frame_index,
                                    output: buffer,
                                };
                                self.eye
                                    .finish(list, &mut self.exposure_allocator, &frame, &mut dump)
                                    .map_err(|e| format!("Resolve exposure: {e}"))?;
                            }
                            Pass::DumpGpu => {
                                if self.eye.packed_display() {
                                    let textures = deferred.ok_or("No output family texture")?;
                                    dump.texture(
                                        "ViewFamilyTexture",
                                        &textures.view_family,
                                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                                    )
                                    .map_err(|e| format!("Dump view family: {e}"))?;
                                } else {
                                    dump.buffer("EditorDisplay", buffer, "PF_FloatRGBA", [x, y])
                                        .map_err(|e| format!("Dump composed viewport: {e}"))?;
                                }
                            }
                            Pass::Primary => {
                                list.SetComputeRootUnorderedAccessView(5, source);
                                list.Dispatch(x.div_ceil(8), y.div_ceil(8), 1);
                                stamp();
                                stamp();
                            }
                        }
                    }
                    Ok(())
                };
                RenderThreadToken::scope(|owner| {
                    FRDGBuilder::execute(
                        &mut self.graph_allocator,
                        owner,
                        |graph| build(graph, *snapshot.read(owner)),
                        record,
                    )
                })
                .map_err(|e| format!("Schedule primary view: {e}"))?;
                if let Some(textures) = deferred {
                    if sky_view.is_some() {
                        textures.finish_sky_view(list);
                    }
                    textures.transition_deferred(list, false);
                    dimensions[..6].copy_from_slice(&primary.unwrap_or_default());
                }
                #[allow(unsafe_code)]
                // SAFETY: Restore the retained graphics pipeline before recording Slate.
                unsafe {
                    list.SetPipelineState(pipeline);
                }
                Self::transition(
                    list,
                    buffer,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                );
            }
        }
        if primary.is_none() || reuse {
            stamp();
            stamp();
            stamp();
            stamp();
            stamp();
            stamp();
        }
        let wireframe = self.wireframe.as_ref().filter(|_| clear.is_none());
        let base_pass = self
            .base_pass
            .as_ref()
            .filter(|p| clear.is_none() && p.active());
        let rasterized =
            base_pass.is_some() || wireframe.is_some_and(wireframe::FWireframePass::active);
        if let Some(pass) = base_pass {
            pass.record(list)
                .map_err(|e| format!("Record GBuffer: {e}"))?;
            if let Some((rect, address)) = pass.resolve(0) {
                dimensions[..6].copy_from_slice(&rect);
                source = address;
            }
        }
        if let Some(pass) = wireframe {
            pass.record(list);
            if let Some((rect, address)) = pass.resolve(0) {
                dimensions[..6].copy_from_slice(&rect);
                source = address;
            }
        }
        stamp();
        use render_core::render_graph_allocator::RenderThreadToken;
        use render_core::render_graph_builder::FRDGBuilder;
        use render_core::render_graph_definitions::{ERDGPassFlags as F, ERHIAccess as A};
        use render_core::render_graph_resources::FRDGTextureDesc;
        enum EOutputPass {
            Slate,
            Dump,
            Readback,
        }
        let dumping = dump.active();
        let size = self.size;
        let setup = |graph: &mut FRDGBuilder<'_, EOutputPass>| -> Result<(), String> {
            let backbuffer = graph.register_external_texture(
                "SlateOutputTexture",
                FRDGTextureDesc::texture_2d(size.into(), "PF_B8G8R8A8"),
                A::PRESENT,
            )?;
            graph.add_pass("SlateUI/ElementBatch", F::RASTER, |p| {
                p.rtv(backbuffer, false)?;
                Ok(EOutputPass::Slate)
            })?;
            if dumping {
                graph.add_pass("DumpGPU/SlateOutputTexture", F::READBACK, |p| {
                    p.copy_source(backbuffer)?;
                    Ok(EOutputPass::Dump)
                })?;
            }
            if readback.is_some() {
                graph.add_pass("Readback", F::READBACK, |p| {
                    p.copy_source(backbuffer)?;
                    Ok(EOutputPass::Readback)
                })?;
            }
            Ok(())
        };
        let mut state = D3D12_RESOURCE_STATE_PRESENT;
        let record = |ctx: render_core::render_graph_pass::FRDGPassContext<'_>,
                      stage: EOutputPass|
         -> Result<(), String> {
            dump.graph_pass("Output", &ctx);
            for barrier in ctx.transitions {
                let after = match barrier.after.access {
                    A::RTV => D3D12_RESOURCE_STATE_RENDER_TARGET,
                    A::COPY_SRC => D3D12_RESOURCE_STATE_COPY_SOURCE,
                    other => return Err(format!("Unexpected presentation access {other:?}")),
                };
                Self::transition(list, &target, state, after);
                state = after;
            }
            match stage {
                EOutputPass::Slate => {
                    dump.begin("SlateUI/ElementBatch", &["Tonemap", "SlateElements"]);
                    let values = [0, clear.unwrap_or_default().to_bits()];
                    #[allow(unsafe_code)]
                    // SAFETY: Both constant arrays are live and the scene PSO uses the two fenced device buffers.
                    unsafe {
                        list.SetPipelineState(pipeline);
                        let rtv = self.rtv.GetCPUDescriptorHandleForHeapStart();
                        self.device.CreateRenderTargetView(&target, None, rtv);
                        list.OMSetRenderTargets(1, Some(&rtv), false, None);
                        list.RSSetViewports(&[D3D12_VIEWPORT {
                            Width: w as f32,
                            Height: h as f32,
                            MaxDepth: 1.,
                            ..Default::default()
                        }]);
                        list.RSSetScissorRects(&[RECT {
                            right: w as i32,
                            bottom: h as i32,
                            ..Default::default()
                        }]);
                        list.SetGraphicsRootSignature(&self.root);
                        if clear.is_none() {
                            for (i, buffer) in self.uploads.iter().enumerate() {
                                let resource = buffer
                                    .as_ref()
                                    .ok_or_else(|| format!("Missing device buffer {i}"))?;
                                list.SetGraphicsRootShaderResourceView(
                                    i as u32,
                                    resource.device.GetGPUVirtualAddress(),
                                );
                            }
                        }
                        dimensions[6] = if primary.is_some() && self.eye.packed_display() {
                            render_target::FSceneTextures::output_pitch(dimensions[2]) / 8
                        } else {
                            0
                        };
                        list.SetGraphicsRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                        list.SetGraphicsRootShaderResourceView(6, source);
                        list.SetGraphicsRoot32BitConstants(3, 2, values.as_ptr().cast(), 0);
                        list.SetGraphicsRoot32BitConstants(2, 6, vertices.as_ptr().cast(), 0);
                        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                        list.DrawInstanced(3, 1, 0, 0);
                        if !additional_views.is_empty() {
                            let base = self.uploads[0]
                                .as_ref()
                                .ok_or("Missing scene upload for view family")?
                                .device
                                .GetGPUVirtualAddress();
                            for (index, view) in additional_views.iter().enumerate() {
                                dimensions.fill(0);
                                let mut input = 0;
                                if let Some((rect, address)) = wireframe
                                    .and_then(|pass| pass.resolve(index + 1))
                                    .or_else(|| base_pass.and_then(|pass| pass.resolve(index + 1)))
                                {
                                    dimensions[..6].copy_from_slice(&rect);
                                    input = address;
                                }
                                list.SetGraphicsRootShaderResourceView(6, input);
                                list.SetGraphicsRoot32BitConstants(
                                    4,
                                    8,
                                    dimensions.as_ptr().cast(),
                                    0,
                                );
                                let [left, top, right, bottom] = view.scissor;
                                list.RSSetScissorRects(&[RECT {
                                    left,
                                    top,
                                    right,
                                    bottom,
                                }]);
                                list.SetGraphicsRootShaderResourceView(
                                    0,
                                    base + view.scene_offset as u64,
                                );
                                list.DrawInstanced(3, 1, 0, 0);
                            }
                        }
                    }
                    if clear.is_none()
                        && let Some(preview) = &self.preview
                    {
                        preview.draw(list, self.size);
                    }
                    if clear.is_none()
                        && let Some(mesh) = &self.mesh_preview
                    {
                        mesh.draw(list, &self.rtv, &target)
                    }
                    stamp();
                    dump.end();
                }
                EOutputPass::Dump => {
                    dump.texture("SlateOutputTexture", &target, state)
                        .map_err(|e| format!("Dump backbuffer: {e}"))?;
                    dump.resolve()
                        .map_err(|e| format!("Resolve dump queries: {e}"))?;
                }
                EOutputPass::Readback => {
                    let buffer = readback
                        .as_ref()
                        .ok_or("No presentation readback destination")?;
                    Self::copy(list, &target, buffer, size, pitch);
                }
            }
            Ok(())
        };
        RenderThreadToken::scope(|owner| {
            FRDGBuilder::execute(&mut self.graph_allocator, owner, setup, record)
        })
        .map_err(|e| format!("Schedule presentation: {e}"))?;
        Self::transition(list, &target, state, D3D12_RESOURCE_STATE_PRESENT);
        stamp();
        if let Some(q) = &mut queries {
            q.resolve(list);
            if self.profile_gpu
                && !reuse
                && screen_probes
                && self
                    .base_pass
                    .as_ref()
                    .and_then(base_pass::FBasePass::deferred)
                    .is_some()
                && let Some([_, _, _, _, x, y]) = primary
            {
                let (atlas, _) = self.probes.as_ref().ok_or("No raw probe headers")?;
                q.resolve_probes(self, list, &atlas[0], [x, y])
                    .map_err(|e| format!("Profile screen probes: {e}"))?;
            }
        }
        let closed = recording
            .close()
            .map_err(|e| format!("Finish frame: {e}"))?;
        render_core::render_graph_allocator::RhiThreadToken::scope(|token| {
            closed.submit(token, &self.queue)
        });
        #[allow(unsafe_code)]
        // SAFETY: The back buffer is in the present state and the direct list has been submitted.
        let presented = unsafe {
            match &self.chain {
                Presentation::Window(chain) => chain.Present(1, DXGI_PRESENT(0)).ok(),
                Presentation::Offscreen(_) => Ok(()),
            }
        };
        let optical_tables_used = gpu_optics.is_some();
        self.wait()
            .map_err(|e| format!("Frame synchronization failed: {e}"))?;
        if optical_tables_used {
            for table in self.atmosphere_luts.iter_mut().flatten() {
                table.ready = true;
            }
        }
        let labels = frame.map_or(&[][..], |f| f.layout.primitive_labels.as_slice());
        self.last_histories = if validating {
            Some(
                dump.histories()
                    .map_err(|e| format!("Read temporal producers: {e}"))?,
            )
        } else {
            None
        };
        if let Some(history) = &mut self.last_histories {
            let rendered = frame.ok_or("Temporal validation requires a scene")?;
            let cards = &rendered
                .base_pass
                .ok_or("Missing surface cache pass")?
                .card_capture;
            let table = rendered
                .layout
                .parameter_table(rendered.scene, cards.page_table)
                .map_err(|e| format!("Read resident page table: {e}"))?;
            history
                .record_pages(table)
                .map_err(|e| format!("Validate surface cache residency: {e}"))?;
        }
        dump.finish(external, labels)
            .map_err(|e| format!("Save GPU frame: {e}"))?;
        drop(allocator);
        if let Some(q) = &queries {
            let mut times = q
                .timings(self.uploads.each_ref().map(|buffer| {
                    if clear.is_some() {
                        0
                    } else {
                        buffer.as_ref().map_or(0, FD3D12Buffer::transferred)
                    }
                }))
                .map_err(|e| format!("Collect frame timings: {e}"))?;
            if primary.is_none()
                || reuse
                || self
                    .base_pass
                    .as_ref()
                    .and_then(base_pass::FBasePass::deferred)
                    .is_none()
            {
                times.base_pass = std::time::Duration::ZERO;
            }
            if clear.is_none()
                && let Some(pass) = &self.base_pass
            {
                times.geometry_upload_bytes = pass.upload_bytes();
                let (faces, cached) = pass.shadow_stats();
                times.shadow_faces = faces;
                times.cached_shadow_faces = if reuse { faces } else { cached };
            }
            if !rasterized && (primary.is_none() || reuse) {
                times.primary = std::time::Duration::ZERO;
            }
            if times.shadow_faces == times.cached_shadow_faces {
                times.shadow_depth = std::time::Duration::ZERO;
            }
            times.probe_resolution = self.probe_resolution;
            times.hardware_ray_tracing = hardware;
            times.acceleration_structure_built = building;
            times.screen_trace_history =
                primary.is_some() && !reuse && self.screen_history.available();
            times.reflection_history = primary.is_some()
                && !reuse
                && self.reflections.active()
                && self.reflections.history_valid();
            times.probe_history =
                primary.is_some() && !reuse && screen_probes && self.probe_history.is_some();
            if primary.is_none() || reuse || !screen_probes {
                times.gather = std::time::Duration::ZERO;
                times.filter = std::time::Duration::ZERO;
            }
            if primary.is_none() || reuse || !self.reflections.active() {
                times.reflections = std::time::Duration::ZERO;
            }
            if !capture {
                times.readback = std::time::Duration::ZERO;
            }
            self.timings = Some(times);
            self.query_heap = queries;
        }
        presented.map_err(|e| format!("DXGI presentation failed: {e}"))?;
        let Some(buffer) = readback else {
            return Ok(None);
        };
        Self::read_bgra(&buffer, [w, h], pitch)
            .map(Some)
            .map_err(|e| format!("Read frame pixels: {e}"))
    }
}

impl FD3D12DynamicRHI {
    /// Copy only initialized texel bytes from a completed presentation or selection readback.
    pub(super) fn read_bgra(
        buffer: &ID3D12Resource,
        [w, h]: [u32; 2],
        pitch: u32,
    ) -> Result<Vec<u8>, String> {
        let row = w as usize * 4;
        let mut pixels = vec![0; row * h as usize];
        let mut ptr = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: Validate the footprint before mapping and skip the uninitialized padding after each row.
        unsafe {
            if row == 0
                || row > pitch as usize
                || buffer.GetDesc().Width < u64::from(pitch) * u64::from(h)
            {
                return Err("Color readback exceeds the available footprint".into());
            }
            buffer
                .Map(0, None, Some(&mut ptr))
                .map_err(|e| format!("Readback mapping failed: {e}"))?;
            for (y, dst) in pixels.chunks_exact_mut(row).enumerate() {
                std::ptr::copy_nonoverlapping(
                    ptr.cast::<u8>().add(y * pitch as usize),
                    dst.as_mut_ptr(),
                    row,
                );
            }
            buffer.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        Ok(pixels)
    }
}
