use super::*;
use rhi::FRHIReflectionParameters;

pub(super) struct FReflectionPass {
    pipeline: ID3D12PipelineState,
    world: ID3D12PipelineState,
    reconstruct: ID3D12PipelineState,
    temporal: ID3D12PipelineState,
    resolved: Option<ID3D12Resource>,
    bilateral: ID3D12PipelineState,
    composite: ID3D12PipelineState,
    history: Option<[ID3D12Resource; 2]>,
    previous: [[f32; 4]; 4],
    use_screen_history: bool,
    phase: u32,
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
            previous: [[0.; 4]; 4],
            use_screen_history: false,
            phase: 0,
            traces: None,
            linear: None,
            parameters: None,
            size: [0; 2],
            bytes: 0,
            layout: Default::default(),
            trace_capacity: 0,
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
            if !(0.0..=1.).contains(&p.max_roughness)
                || !(0.0..=1.).contains(&p.intensity)
                || !(0.0..=1.).contains(&p.fade_length)
                || p.iterations > 100
                || p.reconstruction_samples > 64
                || !p.world_trace_distance.is_finite()
                || p.world_trace_distance < 0.
                || (p.iterations == 0 && p.world_trace_distance == 0.)
            {
                return Err(format!("Invalid reflection settings {p:?}"));
            }
            self.layout = rhi::FRHIReflectionTraceLayout::new(size, p.downsample)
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

    /// Allocate radiance, direction with inverse PDF, hit data and compacted tile queues.
    pub(super) fn trace_bytes(&self) -> usize {
        self.layout.bytes
    }

    /// Reuse the high-water allocation when the view shrinks.
    pub(super) fn missing_storage(&self) -> Option<usize> {
        let capacity = self.linear.as_ref().map_or(0, |(_, bytes)| *bytes);
        (self.bytes > capacity || (self.active() && self.trace_bytes() > self.trace_capacity))
            .then_some(self.bytes)
    }

    /// Install the new UAV after completing the previous frame.
    pub(super) fn install(
        &mut self,
        buffer: ID3D12Resource,
        traces: ID3D12Resource,
        resolved: ID3D12Resource,
        history: [ID3D12Resource; 2],
        bytes: usize,
    ) {
        self.trace_capacity = self.trace_bytes();
        self.traces = Some(traces);
        self.resolved = Some(resolved);
        self.history = Some(history);
        self.phase = 0;
        self.linear = Some((buffer, bytes));
    }

    /// Reject history after camera cuts, scene edits, method switches and resolution changes.
    pub(super) fn reproject(&mut self, projection: Option<rhi::FRHIProbeHistory>) {
        self.previous = [[0.; 4]; 4];
        if let Some(frame) = projection
            && self.parameters.is_some_and(|p| p.world_trace_distance > 0.)
            && self.phase > 0
        {
            self.previous = frame.rows;
            self.previous[3][3] = self.phase as f32;
        }
    }

    /// Select the pre-exposure buffer when the trace samples the previous opaque frame.
    pub(super) fn use_history(&mut self, enabled: bool) {
        self.use_screen_history = enabled;
    }

    /// Report whether this dispatch was allowed to reproject earlier samples.
    pub(super) fn history_valid(&self) -> bool {
        self.previous[3][3] > 0.
    }

    /// Promote only a successfully submitted history surface.
    pub(super) fn complete(&mut self) {
        if let Some(pair) = &mut self.history {
            pair.swap(0, 1);
            self.phase = (self.previous[3][3] as u32) % 1024 + 1;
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
                p.intensity.to_bits(),
                p.iterations | (u32::from(p.downsample) << 8) | (p.reconstruction_samples << 9),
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
            list.SetComputeRoot32BitConstants(12, 16, self.previous.as_ptr().cast(), 0);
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
            list.SetComputeRoot32BitConstants(12, 16, self.previous.as_ptr().cast(), 0);
            list.SetPipelineState(&self.pipeline);
            let lighting = if self.history_valid() && self.use_screen_history {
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
                    "PreviousSceneColor",
                    "StochasticLighting.DepthHistory",
                    "DeferredLighting",
                    "HZB",
                    "BlueNoiseVec2",
                    "GBufferA",
                    "GBufferB",
                    "GBufferC",
                    "SceneDepth",
                ],
            );
            list.Dispatch(x, y, 1);
            dump.end();
            list.SetComputeRoot32BitConstant(14, 0, 11);
            dump.buffer("ReflectionScreen", traces, "ReflectionTrace", extent)
                .map_err(|e| format!("Dump SSR: {e}"))?;
            if self.parameters.is_some_and(|p| p.world_trace_distance > 0.) {
                list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                    },
                    ..Default::default()
                }]);
                // The screen trace consumed HZB through the same slot as the filtered probe atlas.
                list.SetComputeRootShaderResourceView(6, probe_input);
                list.SetComputeRootShaderResourceView(8, exposure_input);
                list.SetPipelineState(inline.unwrap_or(&self.world));
                dump.begin(
                    "Scene/Lumen/ReflectionTraceWorld",
                    &[
                        "ReflectionScreen",
                        "ReflectionScreenRayData",
                        "PreviousEyeAdaptationBuffer",
                        "BlueNoiseVec2",
                        "Scene",
                        "ShadowDepthAtlas",
                        "ScreenProbeIrradiance",
                        "PrimitiveId",
                    ],
                );
                list.Dispatch(x, y, 4);
                dump.end();
                dump.buffer("ReflectionWorld", traces, "ReflectionTrace", extent)
                    .map_err(|e| format!("Dump world reflections: {e}"))?;
            }
            FD3D12DynamicRHI::transition(
                list,
                traces,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            list.SetComputeRootShaderResourceView(8, exposure_input);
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
            list.SetPipelineState(&self.temporal);
            list.SetComputeRootShaderResourceView(6, resolved.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, current.GetGPUVirtualAddress());
            dump.begin(
                "Scene/Lumen/ReflectionDenoiserTemporal",
                &[
                    "ReflectionResolve",
                    "ReflectionResolveDepth",
                    "PreviousReflectionTemporal",
                    "PreviousReflectionMoments",
                    "PreviousEyeAdaptationBuffer",
                    "GBufferA",
                    "GBufferB",
                    "SceneDepth",
                ],
            );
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
