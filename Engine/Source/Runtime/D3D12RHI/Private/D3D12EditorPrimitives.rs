use super::simple::FSimpleElementBuffers;
use super::*;

pub(super) struct FEditorPrimitives {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    buffers: Option<FSimpleElementBuffers>,
    vertices: Vec<rhi::FSimpleElementVertex>,
    scratch: Vec<u8>,
    pub(super) changed: bool,
}

impl FEditorPrimitives {
    /// Use the native simple-element ID interpolant for constant display colors.
    pub(super) fn new(device: &ID3D12Device, vs: &[u8], ps: &[u8]) -> Result<Self, String> {
        let root = FSimpleElementBuffers::signature(device, false)
            .map_err(|e| format!("Editor primitive signature: {e}"))?;
        let elements = FSimpleElementBuffers::layout();
        let pipeline = FD3D12DynamicRHI::graphics_pipeline(device, &root, vs, ps, |desc| {
            desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                pInputElementDescs: elements.as_ptr(),
                NumElements: elements.len() as u32,
            };
            desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
            desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
            desc.DepthStencilState.DepthEnable = TRUE;
            desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
            desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
        })
        .map_err(|e| format!("Editor primitive pipeline: {e}"))?;
        Ok(Self {
            root,
            pipeline,
            buffers: None,
            vertices: Vec::new(),
            scratch: Vec::new(),
            changed: false,
        })
    }

    /// Refresh translated positions only after the previous command list has retired.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        next: &[rhi::FSimpleElementVertex],
    ) -> Result<(), String> {
        self.changed = self.vertices != next;
        if !self.changed {
            return Ok(());
        }
        if !next.len().is_multiple_of(3)
            || next
                .iter()
                .any(|v| v.position.iter().any(|n| !n.is_finite()))
        {
            return Err("Invalid editor triangle stream".into());
        }
        if !next.is_empty() {
            let count =
                u32::try_from(next.len()).map_err(|e| format!("Editor vertex count: {e}"))?;
            let indices: Vec<_> = (0..count).collect();
            if let Some(buffers) = self
                .buffers
                .as_mut()
                .filter(|b| b.fits(next.len(), indices.len()))
            {
                buffers
                    .stream(
                        next,
                        &indices,
                        true,
                        next.len() != self.vertices.len(),
                        &mut self.scratch,
                    )
                    .map_err(|e| format!("Update editor stream: {e}"))?;
            } else {
                self.buffers = Some(
                    FSimpleElementBuffers::new(rhi, next, &indices)
                        .map_err(|e| format!("Allocate editor stream: {e}"))?,
                );
            }
        }
        self.vertices.clear();
        self.vertices.extend_from_slice(next);
        Ok(())
    }

    /// Test against scene depth without changing depth or contributing to exposure.
    pub(super) fn draw(
        &self,
        list: &ID3D12GraphicsCommandList,
        white: &ID3D12DescriptorHeap,
        matrix: &[[f32; 4]; 4],
    ) {
        if self.vertices.is_empty() {
            return;
        }
        let Some(buffers) = &self.buffers else {
            return;
        };
        #[allow(unsafe_code)]
        // SAFETY: The root matches both mounted shaders and the retained coverage texture.
        unsafe {
            list.SetPipelineState(&self.pipeline);
            list.SetGraphicsRootSignature(&self.root);
            list.SetGraphicsRoot32BitConstants(0, 16, matrix.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(0, 16, matrix.as_ptr().cast(), 16);
            list.SetDescriptorHeaps(&[Some(white.clone())]);
            list.SetGraphicsRootDescriptorTable(1, white.GetGPUDescriptorHandleForHeapStart());
        }
        buffers.draw(list);
    }
}
