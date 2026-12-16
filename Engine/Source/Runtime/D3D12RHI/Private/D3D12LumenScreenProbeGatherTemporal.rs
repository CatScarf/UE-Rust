use super::*;

pub(super) struct FScreenProbeGatherTemporalState {
    temporal: ID3D12PipelineState,
    repair: ID3D12PipelineState,
    extent: [u32; 2],
    short_range: Option<ID3D12Resource>,
    history: Option<[ID3D12Resource; 2]>,
    output_is_scratch: bool,
    read_only: bool,
    valid: bool,
    last_filter: rhi::FRHIProbeFilter,
}

impl FScreenProbeGatherTemporalState {
    /// Compile both passes against the deferred root and its existing history SRV.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        let temporal = uav::compute_pso(device, root, &shaders.gather_temporal)
            .map_err(|e| format!("Create temporal reprojection PSO: {e}"))?;
        let repair = uav::compute_pso(device, root, &shaders.gather_history_fix)
            .map_err(|e| format!("Create history repair PSO: {e}"))?;
        Ok(Self {
            temporal,
            repair,
            extent: [0; 2],
            history: None,
            short_range: None,
            output_is_scratch: false,
            read_only: false,
            valid: false,
            last_filter: Default::default(),
        })
    }

    /// Reallocate both sides atomically so a failed resize preserves the existing view.
    pub(super) fn prepare(
        &mut self,
        device: &ID3D12Device,
        extent: [u32; 2],
        filter: rhi::FRHIProbeFilter,
        read_only: bool,
    ) -> Result<(), String> {
        self.read_only = read_only;
        if self.last_filter != filter {
            self.last_filter = filter;
            self.valid = false;
        }
        if self.extent == extent && self.history.is_some() {
            return Ok(());
        }
        let bytes = extent
            .into_iter()
            .try_fold(32usize, |n, d| n.checked_mul(d as usize))
            .filter(|n| *n != 0)
            .ok_or_else(|| format!("Invalid gather size {extent:?}"))?;
        let allocate = |bytes| {
            FD3D12DynamicRHI::commit_buffer(
                device,
                bytes,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COMMON,
            )
        };
        let short_range = allocate(bytes / 4).map_err(|e| format!("Allocate bent normals: {e}"))?;
        self.history = Some([
            allocate(bytes).map_err(|e| format!("Create gather input: {e}"))?,
            allocate(bytes).map_err(|e| format!("Create gather output: {e}"))?,
        ]);
        self.short_range = Some(short_range);
        self.extent = extent;
        self.output_is_scratch = false;
        self.valid = false;
        Ok(())
    }

    /// Install the active pass parameters in the six root words shared with geometry.
    fn bind_filter(list: &ID3D12GraphicsCommandList, constants: &[u32; 6]) {
        #[allow(unsafe_code)]
        // SAFETY: The deferred root uses the same six-word position range for compute dispatches.
        unsafe {
            list.SetComputeRoot32BitConstants(2, 6, constants.as_ptr().cast(), 0)
        }
    }

    /// Expose the previous gather for probe classification only during trace composition.
    pub(super) fn bind_probe_history(
        &self,
        list: &ID3D12GraphicsCommandList,
        has_projection: bool,
    ) -> Result<u32, String> {
        Self::bind_filter(list, &self.last_filter.spatial_constants);
        let enabled = f32::from_bits(self.last_filter.spatial_constants[0]) > 0.;
        if !enabled || !has_projection || !self.valid {
            return Ok(0);
        }
        let previous = self
            .previous_gather()
            .map_err(|e| format!("Select probe classification input: {e}"))?;
        FD3D12DynamicRHI::transition(
            list,
            previous,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        self.bind_reprojection(list, previous);
        Ok(self.last_filter.history_frames.clamp(1, 255))
    }

    /// Recover the readable ping-pong side without changing the next frame's write index.
    fn previous_gather(&self) -> Result<&ID3D12Resource, String> {
        self.history
            .as_ref()
            .map(|pair| &pair[0])
            .ok_or_else(|| "Missing previous gather allocation".to_owned())
    }

    /// Share history distance and normal rejection between probe classification and temporal gather.
    fn bind_reprojection(&self, list: &ID3D12GraphicsCommandList, previous: &ID3D12Resource) {
        #[allow(unsafe_code)]
        // SAFETY: The history is readable and the distance range holds two root constants.
        unsafe {
            list.SetComputeRoot32BitConstants(
                3,
                2,
                self.last_filter.history_distance.as_ptr().cast(),
                0,
            );
            list.SetComputeRootShaderResourceView(11, previous.GetGPUVirtualAddress());
        }
    }

    /// Release the classification read before history repair can reuse this allocation.
    pub(super) fn finish_probe_history(
        &self,
        list: &ID3D12GraphicsCommandList,
    ) -> Result<(), String> {
        let previous = self
            .previous_gather()
            .map_err(|e| format!("Release probe classification input: {e}"))?;
        FD3D12DynamicRHI::transition(
            list,
            previous,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COMMON,
        );
        Ok(())
    }

    /// Schedule the horizon search before gathering any previous lighting.
    fn trace_short_range(
        &self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let target = self
            .short_range
            .as_ref()
            .ok_or("Missing short range AO allocation")?;
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        Self::bind_filter(list, &self.last_filter.horizon_constants);
        dump.begin(
            "Scene/Lumen/ScreenSpaceBentNormal",
            &["SceneDepth", "GBufferA", "BlueNoiseVec2"],
        );
        #[allow(unsafe_code)]
        // SAFETY: The deferred pipeline owns the current root signature and the view spans the complete allocation.
        unsafe {
            list.SetComputeRoot32BitConstant(14, 1, 11);
            list.SetComputeRootUnorderedAccessView(5, target.GetGPUVirtualAddress());
            list.Dispatch(self.extent[0].div_ceil(8), self.extent[1].div_ceil(8), 1);
            list.SetComputeRoot32BitConstant(14, 0, 11);
        }
        dump.end();
        dump.buffer("ScreenSpaceBentNormal", target, "ShortRangeAO", self.extent)
            .map_err(|e| format!("Capture horizon search result: {e}"))?;
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: Temporal reprojection reads the raw moment through the byte-address frame input.
        unsafe {
            list.SetComputeRootShaderResourceView(1, target.GetGPUVirtualAddress())
        }
        Ok(())
    }

    /// Reuse the previous history allocation as the repair target after its final read.
    pub(super) fn record(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        mut dimensions: [u32; 8],
        has_projection: bool,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        self.trace_short_range(list, dump)
            .map_err(|e| format!("Trace short range AO: {e}"))?;
        let pair = self
            .history
            .as_ref()
            .ok_or("Missing screen probe gather targets")?;
        let [previous, next] = pair;
        let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let common = D3D12_RESOURCE_STATE_COMMON;
        FD3D12DynamicRHI::transition(list, previous, common, srv);
        Self::bind_filter(list, &self.last_filter.reprojection_constants);
        FD3D12DynamicRHI::transition(list, next, common, uav);
        self.bind_reprojection(list, previous);
        let reuse = has_projection && self.valid;
        dimensions[7] |= u32::from(reuse) << 13;
        #[allow(unsafe_code)]
        // SAFETY: Each read and write targets a distinct allocation with four uint2 records per pixel.
        unsafe {
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            list.SetPipelineState(&self.temporal);
            list.SetComputeRootUnorderedAccessView(5, next.GetGPUVirtualAddress());
            let inputs = [
                "ScreenProbeIrradiance",
                "ScreenSpaceBentNormal",
                "BlueNoiseScalar",
                "SceneDepth",
                "GBufferA",
                "GBufferB",
                "GBufferC",
                "PrimitiveId",
                "BlueNoiseVec2",
                "PreviousEyeAdaptationBuffer",
                "PreviousGatherHistory",
                "PreviousGatherHistoryDepth",
                "PreviousGatherHistoryNormal",
            ];
            dump.begin(
                "Scene/Lumen/ScreenProbeGather/ScreenProbeTemporalReprojection",
                if reuse { &inputs } else { &inputs[..10] },
            );
            list.Dispatch(self.extent[0].div_ceil(8), self.extent[1].div_ceil(8), 1);
            dump.end();
        }
        let short_range = self
            .short_range
            .as_ref()
            .ok_or("Missing short range result")?;
        FD3D12DynamicRHI::transition(list, short_range, srv, common);
        let repair = dimensions[7] & (1 << 12) != 0 && !self.read_only;
        let name = if repair {
            "GatherTemporal"
        } else {
            "GatherHistory"
        };
        dump.buffer(name, next, "GatherHistory", self.extent)
            .map_err(|e| format!("Read temporal gather: {e}"))?;
        FD3D12DynamicRHI::transition(list, next, uav, srv);
        FD3D12DynamicRHI::transition(list, previous, srv, common);
        if repair {
            self.fix(list, next, previous, dump)
                .map_err(|e| format!("Repair gather history: {e}"))?;
            FD3D12DynamicRHI::transition(list, next, srv, common);
        }
        self.output_is_scratch = !repair;
        let output = if repair { previous } else { next };
        #[allow(unsafe_code)]
        // SAFETY: The selected SRV stays readable through the deferred lighting dispatch.
        unsafe {
            list.SetComputeRootShaderResourceView(11, output.GetGPUVirtualAddress());
        }
        Self::bind_filter(list, &self.last_filter.horizon_constants);

        Ok(())
    }

    /// Apply the disocclusion filter only after temporal reprojection is globally visible.
    fn fix(
        &self,
        list: &ID3D12GraphicsCommandList,
        input: &ID3D12Resource,
        target: &ID3D12Resource,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        Self::bind_filter(list, &self.last_filter.repair_constants);
        #[allow(unsafe_code)]
        // SAFETY: The input has completed reprojection and both buffers match the primary extent.
        unsafe {
            list.SetPipelineState(&self.repair);
            list.SetComputeRootShaderResourceView(11, input.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, target.GetGPUVirtualAddress());
            dump.begin(
                "Scene/Lumen/ScreenProbeGather/ScreenProbeHistoryFix",
                &[
                    "TemporalDiffuseIndirect",
                    "TemporalRoughSpecularIndirect",
                    "TemporalScreenSpaceBentNormal",
                    "FastUpdateMode_NumFramesAccumulated",
                ],
            );
            list.Dispatch(self.extent[0].div_ceil(8), self.extent[1].div_ceil(8), 1);
            dump.end();
        }
        dump.buffer("GatherHistory", target, "GatherHistory", self.extent)
            .map_err(|e| format!("Read repaired lighting: {e}"))?;
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        Ok(())
    }

    /// Return the completed resource to the shared state before reflection tracing starts.
    pub(super) fn finish(&self, list: &ID3D12GraphicsCommandList) -> Result<(), String> {
        let pair = self
            .history
            .as_ref()
            .ok_or("Missing completed gather history")?;
        FD3D12DynamicRHI::transition(
            list,
            &pair[usize::from(self.output_is_scratch)],
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COMMON,
        );
        Ok(())
    }

    /// Publish only after submission so a read-only pass cannot replace the retained gather.
    pub(super) fn complete(&mut self) {
        if !self.read_only
            && let Some(pair) = self.history.as_mut()
        {
            if self.output_is_scratch {
                pair.swap(0, 1);
            }
            self.valid = true;
        }
    }
}
