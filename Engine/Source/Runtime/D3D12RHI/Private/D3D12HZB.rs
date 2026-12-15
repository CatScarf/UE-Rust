use super::*;
use render_core::hzb::FHZBLayout;

pub(super) struct FHierarchicalZBuffer {
    pipeline: ID3D12PipelineState,
    buffer: Option<ID3D12Resource>,
    bytes: usize,
}

impl FHierarchicalZBuffer {
    /// Create a reduction pipeline sharing the deferred texture table.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        code: &[u8],
    ) -> Result<Self, String> {
        let pipeline = uav::compute_pso(device, root, code)
            .map_err(|e| format!("Create HZB compute state: {e}"))?;
        Ok(Self {
            pipeline,
            buffer: None,
            bytes: 0,
        })
    }

    /// Size the complete closest and furthest hierarchy for a primary view.
    pub(super) fn storage(size: [u32; 2]) -> Result<usize, String> {
        FHZBLayout::new(size)
            .map(FHZBLayout::bytes)
            .map_err(|e| format!("Plan depth hierarchy: {e}"))
    }

    /// Keep the allocation across smaller viewports.
    pub(super) fn needs_storage(&self, size: usize) -> bool {
        self.bytes < size
    }

    /// Replace the previous allocation after the submission fence.
    pub(super) fn install(&mut self, buffer: ID3D12Resource, bytes: usize) {
        self.buffer = Some(buffer);
        self.bytes = bytes;
    }

    /// Rebind the hierarchy after the spatial filter replaces the scene input.
    pub(super) fn bind(&self, list: &ID3D12GraphicsCommandList) -> Result<(), String> {
        let buffer = self.buffer.as_ref().ok_or("Missing depth hierarchy")?;
        #[allow(unsafe_code)]
        // SAFETY: The build dispatch transitioned the entire range to non-pixel shader access.
        unsafe {
            list.SetComputeRootShaderResourceView(6, buffer.GetGPUVirtualAddress());
        }
        Ok(())
    }

    /// Publish a synchronized depth range atlas to the screen probe trace.
    pub(super) fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        dimensions: &[u32; 8],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let buffer = self.buffer.as_ref().ok_or("Missing HZB allocation")?;
        let width = dimensions[2];
        let height = dimensions[3];
        let layout =
            FHZBLayout::new([width, height]).map_err(|e| format!("Validate HZB range: {e}"))?;
        let bytes = layout.bytes();
        if bytes > self.bytes {
            return Err(format!("HZB needs {bytes} bytes, allocated {}", self.bytes));
        }
        FD3D12DynamicRHI::transition(
            list,
            buffer,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        #[allow(unsafe_code)]
        // SAFETY: The retained buffer covers every dispatched cell and survives until the frame fence.
        unsafe {
            let address = buffer.GetGPUVirtualAddress();
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            list.SetComputeRootUnorderedAccessView(5, address);
            dump.begin("Scene/BuildHZB", &["SceneDepth"]);
            for (first, [x, y]) in layout.batches() {
                if first != 0 {
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                        },
                        ..Default::default()
                    }]);
                }
                list.SetComputeRoot32BitConstant(4, first, 6);
                list.Dispatch(x, y, 1);
            }
            list.SetComputeRoot32BitConstant(4, dimensions[6], 6);
            dump.end();
            dump.buffer("HZB", buffer, "HZB", [width, height])
                .map_err(|e| format!("Dump HZB: {e}"))?;
            FD3D12DynamicRHI::transition(
                list,
                buffer,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            list.SetComputeRootShaderResourceView(6, address);
        }
        Ok(())
    }
}
