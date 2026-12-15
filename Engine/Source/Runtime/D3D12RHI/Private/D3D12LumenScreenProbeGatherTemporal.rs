use super::*;

pub(super) struct FScreenProbeGatherTemporalState {
    temporal: ID3D12PipelineState,
    repair: ID3D12PipelineState,
    extent: [u32; 2],
    history: Option<[ID3D12Resource; 2]>,
    read: usize,
    valid: bool,
    last_filter: u32,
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
            read: 0,
            valid: false,
            last_filter: 0,
        })
    }

    /// Reallocate both sides atomically so a failed resize preserves the existing view.
    pub(super) fn prepare(
        &mut self,
        device: &ID3D12Device,
        extent: [u32; 2],
        filter: u32,
    ) -> Result<(), String> {
        if self.last_filter != filter {
            self.last_filter = filter;
            self.valid = false;
        }
        if self.extent == extent && self.history.is_some() {
            return Ok(());
        }
        let bytes = extent
            .into_iter()
            .try_fold(24usize, |n, d| n.checked_mul(d as usize))
            .filter(|n| *n != 0)
            .ok_or_else(|| format!("Invalid gather size {extent:?}"))?;
        let allocate = || {
            FD3D12DynamicRHI::commit_buffer(
                device,
                bytes,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COMMON,
            )
        };
        self.history = Some([
            allocate().map_err(|e| format!("Create gather input: {e}"))?,
            allocate().map_err(|e| format!("Create gather output: {e}"))?,
        ]);
        self.extent = extent;
        self.read = 0;
        self.valid = false;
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
        let pair = self
            .history
            .as_ref()
            .ok_or("Missing screen probe gather targets")?;
        let previous = &pair[self.read];
        let next = &pair[1 - self.read];
        let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let common = D3D12_RESOURCE_STATE_COMMON;
        FD3D12DynamicRHI::transition(list, previous, common, srv);
        FD3D12DynamicRHI::transition(list, next, common, uav);
        let reuse = has_projection && self.valid;
        dimensions[7] |= u32::from(reuse) << 13;
        #[allow(unsafe_code)]
        // SAFETY: Each read and write targets a distinct allocation with three uint2 records per pixel.
        unsafe {
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            list.SetPipelineState(&self.temporal);
            list.SetComputeRootShaderResourceView(11, previous.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, next.GetGPUVirtualAddress());
            let mut inputs = vec![
                "ScreenProbeIrradiance",
                "SceneDepth",
                "GBufferA",
                "GBufferB",
                "PrimitiveId",
                "BlueNoiseVec2",
                "PreviousEyeAdaptationBuffer",
            ];
            if reuse {
                inputs.push("PreviousGatherHistory");
            }
            dump.begin(
                "Scene/Lumen/ScreenProbeGather/ScreenProbeTemporalReprojection",
                &inputs,
            );
            list.Dispatch(self.extent[0].div_ceil(8), self.extent[1].div_ceil(8), 1);
            dump.end();
        }
        let repair = dimensions[7] & (1 << 12) != 0;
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
        } else {
            self.read = 1 - self.read;
        }
        #[allow(unsafe_code)]
        // SAFETY: The selected SRV stays readable through the deferred lighting dispatch.
        unsafe {
            list.SetComputeRootShaderResourceView(11, pair[self.read].GetGPUVirtualAddress());
        }
        self.valid = true;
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
        let history = self
            .history
            .as_ref()
            .ok_or("Missing completed gather history")?;
        FD3D12DynamicRHI::transition(
            list,
            &history[self.read],
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COMMON,
        );
        Ok(())
    }
}
