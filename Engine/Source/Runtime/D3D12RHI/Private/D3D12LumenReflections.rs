use super::*;
use rhi::FRHIReflectionParameters;

#[derive(Clone, Copy, Default)]
struct FFeedbackLayout {
    offset: u32,
    capacity: u32,
    page_count: u32,
    tile_word: u32,
    res_level_bias: f32,
    output_size: u32,
    frame: u32,
}

impl FFeedbackLayout {
    /// Reserve two hash slots per compacted entry.
    fn hash_size(self) -> u32 {
        self.output_size * 2
    }

    /// Address the key and count array after the page usage stamps.
    fn hash_start(self) -> u32 {
        self.offset + 1 + self.capacity + self.page_count
    }

    /// Place the compacted table after the hash keys, counts and source indices.
    fn output_start(self) -> u32 {
        self.hash_start() + 2 * self.hash_size()
    }

    /// Append feedback to the packed reflection queues without changing the texture planes.
    fn new(
        layout: &rhi::FRHIReflectionTraceLayout,
        size: [u32; 2],
        cards: &rhi::FRHICardCapture,
    ) -> Result<Self, String> {
        let offset = u32::try_from(layout.bytes / 8)
            .map_err(|e| format!("Feedback allocator address: {e}"))?;
        let parameters = cards.feedback_parameters;
        let capacity = parameters
            .capacity(size)
            .map_err(|e| format!("Size surface feedback: {e}"))?;
        if capacity.div_ceil(64) > 65535 {
            return Err(format!(
                "Feedback requires more than 65535 compute groups for {capacity} entries"
            ));
        }
        let tile_word = parameters
            .tile_word(cards.feedback_jitter)
            .map_err(|e| format!("Pack feedback tile: {e}"))?;
        let output_size = parameters.unique_elements;
        let page_count = u32::try_from(cards.page_table[1] / 2)
            .map_err(|e| format!("Surface page count: {e}"))?;
        offset
            .checked_add(1)
            .and_then(|at| at.checked_add(capacity))
            .and_then(|at| at.checked_add(page_count))
            .and_then(|at| at.checked_add(5 * output_size))
            .ok_or("Feedback queue exceeds shader address range")?;
        Ok(Self {
            offset,
            capacity,
            page_count,
            tile_word,
            res_level_bias: parameters.res_level_bias,
            output_size,
            frame: cards.feedback_frame,
        })
    }

    /// Keep the compacted request header separate from the unpacked per-page usage plane.
    fn request_bytes(self) -> usize {
        if self.capacity == 0 {
            0
        } else {
            self.output_size as usize * 8
        }
    }

    /// Locate the native usage scatter after the append allocator and its data.
    fn usage_start(self) -> u64 {
        u64::from(self.offset + 1 + self.capacity) * 8
    }

    /// Match each usage record to one uint2 of the reflection scratch UAV.
    fn usage_bytes(self) -> usize {
        self.page_count as usize * 8
    }

    /// Stage both planes in the same copy submission and map them once.
    fn readback_bytes(self) -> usize {
        self.request_bytes() + self.usage_bytes()
    }

    /// Reserve a timestamp per virtual page for the high resolution usage scatter.
    fn storage_bytes(self) -> usize {
        if self.capacity == 0 {
            0
        } else {
            (self.output_start() - self.offset + self.output_size) as usize * 8
        }
    }

    /// Bind the allocator, tile sequence and age in the world pass constant range.
    fn bind(self, list: &ID3D12GraphicsCommandList) {
        let values = [self.offset, self.capacity, self.tile_word, self.frame];
        #[allow(unsafe_code)]
        // SAFETY: Four world pass words occupy indices four through seven in the shared constants.
        unsafe {
            list.SetComputeRoot32BitConstants(14, 4, values.as_ptr().cast(), 4);
            list.SetComputeRoot32BitConstant(2, self.page_count, 1);
        }
    }
}

struct FFeedbackReadback {
    resource: ID3D12Resource,
    bytes: usize,
}

impl FFeedbackReadback {
    /// Allocate readback storage independently of the persistent trace UAV.
    fn new(rhi: &FD3D12DynamicRHI, bytes: usize) -> Result<Self, String> {
        let resource = rhi
            .allocate_buffer(bytes, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE)
            .map_err(|e| format!("Allocate surface feedback readback: {e}"))?;
        Ok(Self { resource, bytes })
    }

    /// Read only the allocated feedback range after the frame fence has completed.
    fn publish(
        &self,
        layout: FFeedbackLayout,
        receiver: &rhi::FRHISurfaceCacheFeedback,
    ) -> Result<(), String> {
        let bytes = layout.readback_bytes();
        if bytes == 0 || bytes > self.bytes {
            return Err(format!(
                "Surface feedback needs {bytes} bytes of {}",
                self.bytes
            ));
        }
        let range = D3D12_RANGE {
            Begin: 0,
            End: bytes,
        };
        let mut ptr = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: The completed copy fits the retained readback heap and publish owns its decoded samples.
        unsafe {
            self.resource
                .Map(0, Some(&range), Some(&mut ptr))
                .map_err(|e| format!("Map reflection feedback: {e}"))?;
            let result = if ptr.is_null() {
                Err("Missing surface feedback mapping".to_owned())
            } else {
                let mapped = std::slice::from_raw_parts(ptr.cast::<u8>(), bytes);
                let (requests, usage) = mapped.split_at(layout.request_bytes());
                receiver
                    .publish_with_usage(layout.capacity, requests, usage)
                    .map_err(|e| format!("Decode reflection feedback: {e}"))
            };
            self.resource.Unmap(0, Some(&D3D12_RANGE::default()));
            result
        }
    }
}

struct FFeedbackPipelines {
    clear: ID3D12PipelineState,
    build: ID3D12PipelineState,
    compact: ID3D12PipelineState,
}

impl FFeedbackPipelines {
    /// Keep mounted compaction shaders independent from the fallback reflection PSO.
    fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &[Vec<u8>; 3],
    ) -> Result<Self, String> {
        Ok(Self {
            clear: uav::compute_pso(device, root, &shaders[0])
                .map_err(|e| format!("Create feedback clear pipeline: {e}"))?,
            build: uav::compute_pso(device, root, &shaders[1])
                .map_err(|e| format!("Create feedback hash pipeline: {e}"))?,
            compact: uav::compute_pso(device, root, &shaders[2])
                .map_err(|e| format!("Create feedback compact pipeline: {e}"))?,
        })
    }

    /// Order each table producer before the next kernel reads its counters.
    fn dispatch(list: &ID3D12GraphicsCommandList, pipeline: &ID3D12PipelineState, elements: u32) {
        #[allow(unsafe_code)]
        // SAFETY: All dispatches share the active trace UAV and the same deferred root signature.
        unsafe {
            list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                },
                ..Default::default()
            }]);
            list.SetPipelineState(pipeline);
            list.Dispatch(elements.div_ceil(64), 1, 1);
        }
    }

    /// Compact sampled pages in GPU hash order before transferring their packed hit counts.
    fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        layout: FFeedbackLayout,
        dump: &mut dump_gpu::FDump,
    ) {
        let words = [layout.hash_start(), layout.hash_size(), layout.output_size];
        #[allow(unsafe_code)]
        // SAFETY: The world rays have completed and the first three root words now describe the hash table.
        unsafe {
            list.SetComputeRoot32BitConstants(14, 3, words.as_ptr().cast(), 0);
        }
        dump.begin("Scene/Lumen/SurfaceCacheFeedback/Clear", &[]);
        Self::dispatch(list, &self.clear, layout.hash_size());
        dump.end();
        dump.begin(
            "Scene/Lumen/SurfaceCacheFeedback/Build",
            &["Lumen.FeedbackAllocator", "Lumen.Feedback"],
        );
        Self::dispatch(list, &self.build, layout.capacity);
        dump.end();
        dump.begin(
            "Scene/Lumen/SurfaceCacheFeedback/Compact",
            &["Lumen.Feedback"],
        );
        Self::dispatch(list, &self.compact, layout.hash_size());
        dump.end();
    }
}

pub(super) struct FReflectionPass {
    feedback_pipelines: Option<FFeedbackPipelines>,
    feedback: FFeedbackLayout,
    readback: Option<FFeedbackReadback>,
    pipeline: ID3D12PipelineState,
    world: ID3D12PipelineState,
    reconstruct: ID3D12PipelineState,
    temporal: ID3D12PipelineState,
    resolved: Option<ID3D12Resource>,
    bilateral: ID3D12PipelineState,
    composite: ID3D12PipelineState,
    history: Option<[ID3D12Resource; 2]>,
    previous: rhi::FRHIClipToPrevClip,
    use_screen_history: bool,
    committed_extent: Option<[u32; 2]>,
    traces: Option<ID3D12Resource>,
    linear: Option<(ID3D12Resource, usize)>,
    parameters: Option<FRHIReflectionParameters>,
    size: [u32; 2],
    bytes: usize,
    layout: rhi::FRHIReflectionTraceLayout,
    trace_capacity: usize,
}

impl FReflectionPass {
    /// Share the root layout and scene textures of the deferred lighting dispatch.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        let pipeline = |code: &[u8], label: &str| {
            uav::compute_pso(device, root, code)
                .map_err(|e| format!("Create reflection {label}: {e}"))
        };
        Ok(Self {
            pipeline: pipeline(&shaders.reflections, "screen trace")?,
            world: pipeline(&shaders.reflection_world, "world trace")?,
            reconstruct: pipeline(&shaders.reflection_resolve, "reconstruction")?,
            resolved: None,
            temporal: pipeline(&shaders.reflection_temporal, "temporal filter")?,
            bilateral: pipeline(&shaders.reflection_filter, "spatial filter")?,
            composite: pipeline(
                &shaders.diffuse_indirect_composite,
                "indirect lighting composite",
            )?,
            history: None,
            previous: Default::default(),
            use_screen_history: false,
            committed_extent: None,
            traces: None,
            linear: None,
            parameters: None,
            size: [0; 2],
            bytes: 0,
            layout: Default::default(),
            trace_capacity: 0,
            feedback: Default::default(),
            feedback_pipelines: shaders
                .surface_feedback
                .as_ref()
                .map(|kernels| FFeedbackPipelines::new(device, root, kernels))
                .transpose()
                .map_err(|e| format!("Create feedback pipelines: {e}"))?,
            readback: None,
        })
    }

    /// Reserve two packed half-float colors per primary pixel, before exposure and tonemapping.
    pub(super) fn configure(
        &mut self,
        parameters: Option<FRHIReflectionParameters>,
        size: [u32; 2],
    ) -> Result<(), String> {
        self.parameters = parameters;
        self.size = size;
        self.bytes = 0;
        if let Some(p) = parameters {
            p.denoiser
                .validate()
                .map_err(|e| format!("Configure reflection filter: {e}"))?;
            if !(0.0..=1.).contains(&p.max_roughness)
                || !p.foliage_roughness.is_finite()
                || !(0.0..=1.).contains(&p.intensity)
                || !(0.0..=1.).contains(&p.fade_length)
                || p.iterations > 255
                || !p.relative_depth_thickness.is_finite()
                || !p.history_depth_thickness.is_finite()
                || !p.sampling_bias.is_finite()
                || !p.max_ray_intensity.is_finite()
                || p.max_ray_intensity < 0.
                || p.max_ray_directions == 0
                || !(0.001..=1.).contains(&p.contrast)
                || !p.specular_scale.is_finite()
                || p.specular_scale < 0.
                || !(-1.0..=1.0).contains(&p.scene_color_normal_threshold)
                || !p.scene_color_relative_depth_thickness.is_finite()
                || p.scene_color_relative_depth_thickness < 0.
                || p.reconstruction_samples > 64
                || !p.world_trace_distance.is_finite()
                || p.distant_screen_trace
                    .is_some_and(|trace| !trace.is_valid())
                || p.world_trace_distance < 0.
                || (p.iterations == 0 && p.world_trace_distance == 0.)
            {
                return Err(format!("Invalid reflection settings {p:?}"));
            }
            self.layout = rhi::FRHIReflectionTraceLayout::with_factor(size, p.trace_factor)
                .map_err(|e| format!("Configure reflection grid: {e}"))?;
            self.bytes = (size[0] as usize)
                .checked_mul(size[1] as usize)
                .and_then(|pixels| pixels.checked_mul(16))
                .ok_or("Reflection extent overflow")?;
        }
        Ok(())
    }

    /// Avoid creating a second resolve pass for views without dedicated reflection rays.
    pub(super) fn active(&self) -> bool {
        self.parameters.is_some()
    }

    /// Use a separate readback high-water mark when the view or reflection method changes.
    pub(super) fn prepare_feedback(
        rhi: &mut FD3D12DynamicRHI,
        cards: Option<&rhi::FRHICardCapture>,
    ) -> Result<(), String> {
        let pass = &rhi.reflections;
        let layout = if let Some(cards) = cards
            && cards.page_table[1] > 0
            && cards.feedback_parameters.enabled
            && pass.feedback_pipelines.is_some()
            && pass
                .parameters
                .is_some_and(|p| p.world_trace_distance > 0. && p.hardware.surface_cache_feedback)
            && rhi.ray_tracing.as_ref().is_some_and(|rt| rt.active())
        {
            FFeedbackLayout::new(&pass.layout, pass.size, cards)
                .map_err(|e| format!("Build reflection feedback layout: {e}"))?
        } else {
            FFeedbackLayout::default()
        };
        let bytes = layout.readback_bytes();
        if bytes > 0 && pass.readback.as_ref().is_none_or(|r| r.bytes < bytes) {
            rhi.reflections.readback = Some(
                FFeedbackReadback::new(rhi, bytes)
                    .map_err(|e| format!("Prepare reflection feedback: {e}"))?,
            );
        }
        rhi.reflections.feedback = layout;
        Ok(())
    }

    /// Publish only a submitted world trace after the normal presentation fence.
    pub(super) fn complete_feedback(&self, base: Option<&rhi::FRHIBasePass>) -> Result<(), String> {
        if self.feedback.capacity == 0 {
            return Ok(());
        }
        let receiver = &base
            .ok_or("Missing reflection card capture")?
            .card_capture
            .feedback;
        self.readback
            .as_ref()
            .ok_or("Missing completed reflection feedback")?
            .publish(self.feedback, receiver)
            .map_err(|e| format!("Complete surface feedback: {e}"))
    }

    /// Copy the append count and requests together before the trace buffer changes to an SRV.
    fn copy_feedback(
        &self,
        list: &ID3D12GraphicsCommandList,
        traces: &ID3D12Resource,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let layout = self.feedback;
        if layout.capacity == 0 {
            return Ok(());
        }
        let target = self
            .readback
            .as_ref()
            .ok_or("Missing surface feedback staging resource")?;
        let offset = u64::from(layout.output_start()) * 8;
        let bytes = layout.readback_bytes();
        if bytes > target.bytes || self.trace_bytes() > self.trace_capacity {
            return Err("Reflection feedback copy exceeds device storage".into());
        }
        dump.begin("Scene/Lumen/SurfaceCacheFeedback", &["ReflectionWorld"]);
        dump.feedback(traces, u64::from(layout.offset) * 8, layout.capacity)
            .map_err(|e| format!("Capture surface feedback: {e}"))?;
        dump.end();
        self.feedback_pipelines
            .as_ref()
            .ok_or("Missing feedback pipelines")?
            .record(list, layout, dump);
        dump.begin(
            "Scene/Lumen/SurfaceCacheFeedback/Readback",
            &["Lumen.Feedback"],
        );
        dump.compacted_feedback(traces, offset, layout.request_bytes())
            .map_err(|e| format!("Capture compacted feedback: {e}"))?;
        FD3D12DynamicRHI::transition(
            list,
            traces,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: Both buffers are retained through presentation and the active span is bounded above.
        unsafe {
            let requests = layout.request_bytes() as u64;
            list.CopyBufferRegion(&target.resource, 0, traces, offset, requests);
            list.CopyBufferRegion(
                &target.resource,
                requests,
                traces,
                layout.usage_start(),
                layout.usage_bytes() as u64,
            );
        }
        FD3D12DynamicRHI::transition(
            list,
            traces,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        dump.end();
        Ok(())
    }

    /// Allocate radiance, direction with inverse PDF, hit data and compacted tile queues.
    pub(super) fn trace_bytes(&self) -> usize {
        self.layout.bytes + self.feedback.storage_bytes()
    }

    /// Reuse the high-water allocation when the view shrinks.
    pub(super) fn missing_storage(&self) -> Option<usize> {
        let capacity = self.linear.as_ref().map_or(0, |(_, bytes)| *bytes);
        (self.bytes > capacity).then_some(self.bytes)
    }

    /// Grow transient trace and feedback storage without discarding temporal radiance or moments.
    pub(super) fn reserve_traces(rhi: &mut FD3D12DynamicRHI) -> Result<(), String> {
        let required = rhi.reflections.trace_bytes();
        if !rhi.reflections.active() || required <= rhi.reflections.trace_capacity {
            return Ok(());
        }
        let capacity = required
            .checked_next_multiple_of(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT as usize)
            .ok_or("Reflection trace allocation overflow")?;
        let traces = rhi
            .allocate_buffer(
                capacity,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
            .map_err(|e| format!("Allocate reflection trace storage: {e}"))?;
        rhi.reflections.traces = Some(traces);
        rhi.reflections.trace_capacity = capacity;
        Ok(())
    }

    /// Install the new UAV after completing the previous frame.
    pub(super) fn install(
        &mut self,
        buffer: ID3D12Resource,

        resolved: ID3D12Resource,
        history: [ID3D12Resource; 2],
        bytes: usize,
    ) {
        self.resolved = Some(resolved);
        self.history = Some(history);
        self.committed_extent = None;
        self.linear = Some((buffer, bytes));
    }

    /// Share the opaque camera projection even if temporal reflection moments are unavailable.
    pub(super) fn reproject(
        &mut self,
        projection: Option<rhi::FRHIProbeHistory>,
        frame_index: u32,
    ) {
        let history =
            projection.filter(|_| self.parameters.is_some_and(|p| p.world_trace_distance > 0.));
        self.previous = history
            .map(|frame| frame.clip_to_prev_clip)
            .unwrap_or_default()
            .for_frame(history.is_some(), frame_index);
    }

    /// Select the pre-exposure buffer when the trace samples the previous opaque frame.
    pub(super) fn use_history(&mut self, enabled: bool) {
        self.use_screen_history = enabled;
    }

    /// Require a previous opaque projection and a matching pair of accumulated moments.
    pub(super) fn history_valid(&self) -> bool {
        self.previous.is_valid()
            && self.committed_extent == Some(self.size)
            && self.parameters.is_some_and(|p| p.temporal)
    }

    /// Choose the previous opaque input independently of denoiser moment validity.
    fn has_screen_input(&self) -> bool {
        self.use_screen_history && self.previous.is_valid()
    }

    /// Keep the stochastic frame number on views tracing against the current base pass.
    fn screen_projection(&self) -> rhi::FRHIClipToPrevClip {
        self.previous
            .for_frame(self.has_screen_input(), self.previous.rows[3][3].to_bits())
    }

    /// Resolve the two input planes consumed by the mounted HZB and inline hit tests.
    fn screen_inputs(&self) -> [&'static str; 2] {
        if self.has_screen_input() {
            ["PreviousSceneColor", "StochasticLighting.DepthHistory"]
        } else {
            ["Emissive", "SceneDepth"]
        }
    }

    /// Preserve the last writable history while read-only views use the scratch plane.
    pub(super) fn complete(&mut self, read_only: bool) {
        if read_only {
            return;
        }
        self.committed_extent = None;
        if self
            .parameters
            .is_some_and(|p| p.temporal && p.world_trace_distance > 0.)
            && let Some(pair) = &mut self.history
        {
            pair.swap(0, 1);
            self.committed_extent = Some(self.size);
        }
    }
    /// Send linear lighting to scratch storage only when reflections will consume it.
    pub(super) fn begin(
        &self,
        list: &ID3D12GraphicsCommandList,
        output: u64,
    ) -> Result<u64, String> {
        let mut constants = [0u32; 5];
        let target = if let Some(p) = self.parameters {
            constants = [
                p.max_roughness.to_bits(),
                p.fade_length.to_bits(),
                if p.world_trace_distance > 0. {
                    p.max_ray_intensity.to_bits()
                } else {
                    p.intensity.to_bits()
                },
                p.iterations
                    | ((p.trace_factor[0] - 1) << 8)
                    | ((p.trace_factor[1] - 1) << 9)
                    | (u32::from(p.temporal) << 10)
                    | (p.reconstruction_samples << 11),
                p.world_trace_distance.to_bits(),
            ];
            let (radiance, _) = self
                .linear
                .as_ref()
                .ok_or("Missing reflection input buffer")?;
            FD3D12DynamicRHI::transition(
                list,
                radiance,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
            #[allow(unsafe_code)]
            // SAFETY: This buffer is retained until the frame fence and sized for both lighting planes.
            unsafe {
                radiance.GetGPUVirtualAddress()
            }
        } else {
            output
        };
        #[allow(unsafe_code)]
        // SAFETY: The deferred root signature reserves five words for the reflection settings.
        unsafe {
            list.SetComputeRoot32BitConstants(9, 5, constants.as_ptr().cast(), 0);
            list.SetComputeRoot32BitConstants(12, 16, self.previous.rows.as_ptr().cast(), 0);
        }
        Ok(target)
    }

    /// Transition lighting to read-only before tracing and writing the final display color.
    pub(super) fn resolve(
        &self,
        list: &ID3D12GraphicsCommandList,
        output: u64,
        probe_input: u64,
        exposure_input: u64,
        inline: Option<&ID3D12PipelineState>,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let (radiance, _) = self
            .linear
            .as_ref()
            .ok_or("Missing linear reflection input")?;
        dump.buffer("DeferredLighting", radiance, "LightingPair", self.size)
            .map_err(|e| format!("Dump deferred radiance: {e}"))?;
        FD3D12DynamicRHI::transition(
            list,
            radiance,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        let traces = self
            .traces
            .as_ref()
            .ok_or("Missing reflection hit buffer")?;
        let resolved = self
            .resolved
            .as_ref()
            .ok_or("Missing resolved reflection storage")?;
        FD3D12DynamicRHI::transition(
            list,
            resolved,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        let [current, previous] = self.history.as_ref().ok_or("Missing reflection history")?;
        FD3D12DynamicRHI::transition(
            list,
            previous,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        FD3D12DynamicRHI::transition(
            list,
            current,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        let extent = self.layout.extent;
        FD3D12DynamicRHI::transition(
            list,
            traces,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        #[allow(unsafe_code)]
        // SAFETY: Each allocation covers the dispatch and the barrier orders trace writes before resolve reads.
        unsafe {
            list.SetComputeRootShaderResourceView(11, previous.GetGPUVirtualAddress());
            let parameters = self
                .parameters
                .ok_or("Missing active reflection parameters")?;
            let mut projection = self.screen_projection().rows;
            projection[0][3] = f32::from_bits(parameters.screen_minimum_occupancy);
            list.SetComputeRoot32BitConstants(12, 16, projection.as_ptr().cast(), 0);
            let [trace_color, trace_depth] = self.screen_inputs();
            // Keep the trace threshold independent of sampling bias and denoiser history tests.
            list.SetComputeRoot32BitConstant(2, parameters.foliage_roughness.to_bits(), 0);
            let trace_controls = [
                parameters.relative_depth_thickness.to_bits(),
                parameters.history_depth_thickness.to_bits(),
                parameters.sampling_bias.to_bits(),
                parameters.max_ray_directions,
            ];
            list.SetComputeRoot32BitConstants(14, 4, trace_controls.as_ptr().cast(), 0);
            list.SetComputeRoot32BitConstant(14, parameters.denoiser.smooth_bias.to_bits(), 8);
            list.SetPipelineState(&self.pipeline);
            let lighting = if self.has_screen_input()
                || (inline.is_some() && parameters.world_trace_distance > 0.)
            {
                exposure_input
            } else {
                radiance.GetGPUVirtualAddress()
            };
            list.SetComputeRootShaderResourceView(8, lighting);
            list.SetComputeRootUnorderedAccessView(5, traces.GetGPUVirtualAddress());
            let [x, y] = self.layout.groups;
            dump.begin(
                "Scene/Lumen/ReflectionTraceScreen",
                &[
                    "PreviousEyeAdaptationBuffer",
                    trace_color,
                    trace_depth,
                    "DeferredLighting",
                    "HZB",
                    "BlueNoiseVec2",
                    "GBufferA",
                    "GBufferB",
                    "GBufferC",
                    "SceneDepth",
                ],
            );
            self.feedback.bind(list);
            list.Dispatch(x, y, 1);
            dump.end();
            list.SetComputeRoot32BitConstant(14, 0, 11);
            dump.buffer("ReflectionScreen", traces, "ReflectionTrace", extent)
                .map_err(|e| format!("Dump SSR: {e}"))?;
            if parameters.world_trace_distance > 0. {
                list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                    },
                    ..Default::default()
                }]);
                // Inline rays retain the depth pyramid for the distant screen continuation.
                if inline.is_none() {
                    list.SetComputeRootShaderResourceView(6, probe_input);
                }
                list.SetComputeRootShaderResourceView(8, exposure_input);
                if inline.is_some() {
                    let settings = parameters;
                    let continuation = settings
                        .hardware
                        .continuation_constants()
                        .map_err(|e| format!("Bind reflection hardware traversal: {e}"))?;
                    list.SetComputeRoot32BitConstants(2, 4, continuation.as_ptr().cast(), 2);
                    let traversal = radiance_cache::FLumenHardwareRayTracingParameters::new(
                        settings.world_trace_distance,
                        settings.traversal,
                    )
                    .map_err(|e| format!("Prepare reflection traversal: {e}"))?;
                    traversal.bind(list);
                    // Reflection rays cull back faces and leave the receiver skip distance unused.
                    list.SetComputeRoot32BitConstant(
                        14,
                        settings.traversal.surface_cache_depth_bias.to_bits(),
                        2,
                    );
                    // The previous clip transform occupies xyz and the frame index occupies the last word.
                    let mut previous = self.screen_projection().rows;
                    let distant = settings.distant_screen_trace;
                    previous[0][3] = distant.map_or(0., |p| p.start_distance);
                    previous[1][3] = distant.map_or(0., |p| p.max_trace_distance);
                    previous[2][3] = distant.map_or(0., |p| p.depth_threshold);
                    list.SetComputeRoot32BitConstants(12, 16, previous.as_ptr().cast(), 0);
                    list.SetComputeRoot32BitConstant(
                        14,
                        distant.map_or(0, |p| p.step_offset_bias.to_bits()),
                        3,
                    );
                    let depth_test = if settings.sample_scene_color {
                        settings.scene_color_relative_depth_thickness.to_bits()
                    } else {
                        0
                    };
                    list.SetComputeRoot32BitConstant(
                        14,
                        settings.scene_color_normal_threshold.to_bits(),
                        0,
                    );
                    list.SetComputeRoot32BitConstant(14, depth_test, 11);
                    self.feedback.bind(list);
                    list.SetComputeRoot32BitConstant(
                        2,
                        (self.feedback.res_level_bias + 0.5).to_bits(),
                        1,
                    );
                }
                list.SetPipelineState(inline.unwrap_or(&self.world));
                dump.begin(
                    "Scene/Lumen/ReflectionTraceWorld",
                    &[
                        "ReflectionScreen",
                        "HZB",
                        "ReflectionScreenRayData",
                        trace_color,
                        trace_depth,
                        "SceneDepth",
                        "PreviousEyeAdaptationBuffer",
                        "BlueNoiseVec2",
                        "Scene",
                        "Lumen.Cards",
                        "Lumen.MeshCards",
                        "Lumen.PageTable",
                        "Lumen.PrimitiveInstanceOffsets",
                        "Lumen.SceneInstanceIndexToMeshCardsIndexBuffer",
                        "Lumen.SceneFinalLighting",
                        "Lumen.SceneDepth",
                    ],
                );
                list.Dispatch(x, y, 4);
                if inline.is_some() {
                    list.SetComputeRootShaderResourceView(6, probe_input);
                }
                list.SetComputeRoot32BitConstants(12, 16, self.previous.rows.as_ptr().cast(), 0);
                list.SetComputeRoot32BitConstant(14, 0, 11);
                dump.end();
                dump.buffer("ReflectionWorld", traces, "ReflectionTrace", extent)
                    .map_err(|e| format!("Dump world reflections: {e}"))?;
                self.copy_feedback(list, traces, dump)
                    .map_err(|e| format!("Record Lumen reflection feedback: {e}"))?;
            }
            FD3D12DynamicRHI::transition(
                list,
                traces,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            list.SetComputeRootShaderResourceView(8, exposure_input);

            let reconstruction = parameters.denoiser.reconstruction_constants();
            list.SetComputeRoot32BitConstants(14, 4, reconstruction.as_ptr().cast(), 0);
            list.SetPipelineState(&self.reconstruct);
            list.SetComputeRootShaderResourceView(6, traces.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, resolved.GetGPUVirtualAddress());
            dump.begin(
                "Scene/Lumen/ReflectionResolve",
                &[
                    "ReflectionWorld",
                    "ReflectionWorldRayData",
                    "ReflectionWorldHit",
                    "ReflectionScreen",
                    "ReflectionScreenRayData",
                    "ReflectionScreenHit",
                    "PreviousEyeAdaptationBuffer",
                    "GBufferB",
                    "GBufferA",
                    "SceneDepth",
                ],
            );
            list.Dispatch(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
            dump.end();
            dump.buffer(
                "ReflectionResolve",
                resolved,
                "ReflectionHistory",
                self.size,
            )
            .map_err(|e| format!("Dump resolved reflection: {e}"))?;
            FD3D12DynamicRHI::transition(
                list,
                resolved,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            let filter = parameters.denoiser.filter_constants();
            list.SetComputeRoot32BitConstants(14, 9, filter.as_ptr().cast(), 0);
            list.SetPipelineState(&self.temporal);
            list.SetComputeRootShaderResourceView(6, resolved.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, current.GetGPUVirtualAddress());
            let inputs = [
                "ReflectionResolve",
                "ReflectionResolveDepth",
                "PreviousEyeAdaptationBuffer",
                "GBufferA",
                "GBufferB",
                "SceneDepth",
                "PreviousReflectionTemporal",
                "PreviousReflectionMoments",
            ];
            let valid = self.history_valid();
            if !valid {
                let transform = self
                    .previous
                    .for_frame(false, self.previous.rows[3][3].to_bits());
                list.SetComputeRoot32BitConstants(12, 16, transform.rows.as_ptr().cast(), 0);
            }
            let reads = if valid { &inputs[..] } else { &inputs[..6] };
            dump.begin("Scene/Lumen/ReflectionDenoiserTemporal", reads);
            list.Dispatch(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
            dump.end();
            dump.buffer(
                "ReflectionTemporal",
                current,
                "ReflectionHistory",
                self.size,
            )
            .map_err(|e| format!("Capture reflection history: {e}"))?;
            FD3D12DynamicRHI::transition(
                list,
                current,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            FD3D12DynamicRHI::transition(
                list,
                resolved,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
            list.SetPipelineState(&self.bilateral);
            list.SetComputeRootShaderResourceView(6, current.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, resolved.GetGPUVirtualAddress());
            dump.begin(
                "Scene/Lumen/ReflectionDenoiserSpatial",
                &[
                    "ReflectionTemporal",
                    "ReflectionNumFramesAccumulated",
                    "ReflectionMoments",
                    "GBufferA",
                    "GBufferB",
                    "SceneDepth",
                ],
            );
            list.Dispatch(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
            dump.end();
            dump.buffer("ReflectionSpatial", resolved, "PF_FloatRGBA", self.size)
                .map_err(|e| format!("Capture spatially filtered reflections: {e}"))?;
            FD3D12DynamicRHI::transition(
                list,
                resolved,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            list.SetComputeRootShaderResourceView(8, radiance.GetGPUVirtualAddress());
            list.SetComputeRootShaderResourceView(6, resolved.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, output);
            let composite = [
                parameters.contrast.to_bits(),
                parameters.specular_scale.to_bits(),
            ];
            list.SetComputeRoot32BitConstants(14, 2, composite.as_ptr().cast(), 0);
            list.SetPipelineState(&self.composite);
            dump.begin(
                "Scene/DiffuseIndirectComposite",
                &[
                    "DeferredLighting",
                    "ReflectionSpatial",
                    "PreintegratedGF",
                    "GBufferB",
                    "GBufferC",
                    "GBufferA",
                    "SceneDepth",
                ],
            );
            list.Dispatch(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
            dump.end();
        }
        Ok(())
    }
}
