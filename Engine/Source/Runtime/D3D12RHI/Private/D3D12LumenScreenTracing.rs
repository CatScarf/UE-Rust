use super::*;

pub(super) struct FScreenTraceHistory {
    pipeline: ID3D12PipelineState,
    storage: Option<(ID3D12Resource, usize)>,
    extent: [u32; 2],
    valid: bool,
    committed_extent: Option<[u32; 2]>,
    read_only: bool,
}

impl FScreenTraceHistory {
    /// Keep screen radiance separate from the denoised reflection and gather histories.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        Ok(Self {
            pipeline: uav::compute_pso(device, root, &shaders.screen_trace_history)
                .map_err(|e| format!("Create screen history pipeline: {e}"))?,
            storage: None,
            extent: [0; 2],
            valid: false,
            committed_extent: None,
            read_only: false,
        })
    }

    /// Retain one linear color and reversed depth record per primary pixel.
    pub(super) fn configure(
        rhi: &mut FD3D12DynamicRHI,
        size: [u32; 2],
        enabled: bool,
        reproject: bool,
        read_only: bool,
    ) -> Result<(), String> {
        let state = &mut rhi.screen_history;
        state.valid = enabled && reproject && state.committed_extent == Some(size);
        state.read_only = read_only;
        state.extent = if enabled { size } else { [0; 2] };
        if !enabled || read_only {
            return Ok(());
        }
        let bytes = size
            .into_iter()
            .try_fold(16usize, |n, d| n.checked_mul(d as usize))
            .filter(|n| *n > 0 && *n <= u32::MAX as usize)
            .ok_or_else(|| format!("Invalid screen history extent {size:?}"))?;
        if state
            .storage
            .as_ref()
            .is_none_or(|(_, capacity)| *capacity < bytes)
        {
            let buffer = rhi
                .allocate_buffer(
                    bytes,
                    D3D12_HEAP_TYPE_DEFAULT,
                    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                )
                .map_err(|e| format!("Allocate {bytes} bytes of scene history: {e}"))?;
            rhi.screen_history.storage = Some((buffer, bytes));
            rhi.screen_history.valid = false;
            rhi.screen_history.committed_extent = None;
        }
        Ok(())
    }

    /// Indicate that the previous scene is compatible with this viewport.
    pub(super) fn available(&self) -> bool {
        self.valid
    }

    /// Make only a completed frame eligible for reprojection.
    pub(super) fn complete(&mut self) {
        if !self.read_only {
            self.committed_extent = (self.extent != [0; 2]).then_some(self.extent);
        }
    }

    /// Import history once before both tracing passes and expose exactly the consumed pixels.
    pub(super) fn begin(
        &self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
    ) -> Result<Option<u64>, String> {
        if !self.valid {
            return Ok(None);
        }
        let (buffer, _) = self
            .storage
            .as_ref()
            .ok_or("Missing previous screen history")?;
        let mut state = D3D12_RESOURCE_STATE_COMMON;
        if dump.active() {
            FD3D12DynamicRHI::transition(
                list,
                buffer,
                state,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
            state = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
            dump.begin("Scene/Lumen/ImportScreenTraceHistory", &[]);
            dump.end();
            dump.buffer(
                "ScreenTraceHistory",
                buffer,
                "ScreenTraceHistory",
                self.extent,
            )
            .map_err(|e| format!("Read previous scene color and depth: {e}"))?;
        }
        FD3D12DynamicRHI::transition(
            list,
            buffer,
            state,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: The backing allocation survives all dispatches until the frame fence.
        unsafe {
            Ok(Some(buffer.GetGPUVirtualAddress()))
        }
    }

    /// Save resolved HDR lighting after fog and before post processing.
    pub(super) fn store(
        &self,
        list: &ID3D12GraphicsCommandList,
        scene: Option<&ID3D12Resource>,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        if self.extent == [0; 2] {
            return Ok(());
        }
        if self.read_only {
            if self.valid {
                let (buffer, _) = self
                    .storage
                    .as_ref()
                    .ok_or("Missing borrowed scene history")?;
                FD3D12DynamicRHI::transition(
                    list,
                    buffer,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COMMON,
                );
            }
            return Ok(());
        }
        let scene = scene.ok_or("Missing linear screen history source")?;
        let (buffer, _) = self
            .storage
            .as_ref()
            .ok_or("Missing screen history target")?;
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        FD3D12DynamicRHI::transition(
            list,
            buffer,
            if self.valid {
                read
            } else {
                D3D12_RESOURCE_STATE_COMMON
            },
            write,
        );
        FD3D12DynamicRHI::transition(list, scene, write, read);
        let [w, h] = self.extent;
        dump.begin(
            "Scene/Lumen/StoreScreenTraceHistory",
            &["SceneColor", "SceneDepth", "PrimitiveId"],
        );
        #[allow(unsafe_code)]
        // SAFETY: The deferred root exposes t10 and u0, each sized for the primary rectangle.
        unsafe {
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRootShaderResourceView(8, scene.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, buffer.GetGPUVirtualAddress());
            list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
        }
        dump.end();
        FD3D12DynamicRHI::transition(list, scene, read, write);
        Ok(())
    }
}
