use super::simple::FSimpleElementBuffers;
use super::*;
use rhi::FRHIWireframe;

pub(super) struct FWireframePass {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    white: Option<(FD3D12Texture, ID3D12DescriptorHeap)>,
    panes: Vec<FWireframePane>,
}

struct FWireframePane {
    color: super::resolve::FPackedSceneColor,
    rect: [u32; 4],
    index: usize,
    transform: [[f32; 4]; 4],
    mesh: Option<FSimpleElementBuffers>,
    vertices: Vec<rhi::FSimpleElementVertex>,
    indices: Vec<u32>,
}

impl FWireframePass {
    /// Use the native simple element shader pair for per-vertex mesh coloration.
    pub(super) fn new(device: &ID3D12Device, vertex: &[u8], pixel: &[u8]) -> Result<Self, String> {
        let root = FSimpleElementBuffers::signature(device, true)
            .map_err(|e| format!("Wireframe signature: {e}"))?;
        let elements = FSimpleElementBuffers::layout();
        let pipeline = FD3D12DynamicRHI::graphics_pipeline(device, &root, vertex, pixel, |desc| {
            desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                pInputElementDescs: elements.as_ptr(),
                NumElements: elements.len() as u32,
            };
            desc.RasterizerState.FillMode = D3D12_FILL_MODE_WIREFRAME;
            desc.RTVFormats[0] = DXGI_FORMAT_R16G16B16A16_FLOAT;
        })
        .map_err(|e| format!("Wireframe graphics pipeline: {e}"))?;
        Ok(Self {
            root,
            pipeline,
            white: None,
            panes: Vec::new(),
        })
    }

    /// Supply an opaque white material for the vertex color modulation.
    pub(super) fn white(
        rhi: &mut FD3D12DynamicRHI,
    ) -> Result<(FD3D12Texture, ID3D12DescriptorHeap), String> {
        let texture = rhi
            .create_texture_2d([1, 1], &[&[255; 4]])
            .map_err(|e| format!("Wireframe texture: {e}"))?;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: One typed texture and its immutable shader descriptor share the pass lifetime.
        let heap = unsafe {
            let heap: ID3D12DescriptorHeap = rhi
                .device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Wireframe heap: {e}"))?;
            rhi.device.CreateShaderResourceView(
                &texture.resource,
                None,
                heap.GetCPUDescriptorHandleForHeapStart(),
            );
            heap
        };
        Ok((texture, heap))
    }

    /// Reuse targets and mesh streams independently across camera and layout changes.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        frames: &[FRHIWireframe],
    ) -> Result<(), String> {
        self.panes.truncate(frames.len());
        if frames.is_empty() {
            return Ok(());
        }
        if self.white.is_none() {
            self.white = Some(Self::white(rhi).map_err(|e| format!("Wireframe material: {e}"))?);
        }
        for (slot, frame) in frames.iter().enumerate() {
            let [l, t, w, h] = frame.rect;
            if w == 0
                || h == 0
                || w > rhi.size.0
                || h > rhi.size.1
                || l > rhi.size.0 - w
                || t > rhi.size.1 - h
            {
                return Err(format!("Invalid wireframe viewport {:?}", frame.rect));
            }
            if self.panes.get(slot).is_none_or(|p| p.color.sizes != [w, h]) {
                let pane = FWireframePane::new(rhi, [w, h])
                    .map_err(|e| format!("Wireframe pane {slot}: {e}"))?;
                if slot == self.panes.len() {
                    self.panes.push(pane)
                } else {
                    self.panes[slot] = pane
                }
            }
            self.panes[slot]
                .update(rhi, frame)
                .map_err(|e| format!("Upload pane {slot}: {e}"))?;
        }
        Ok(())
    }

    /// Identify submissions contributing hardware rasterization time.
    pub(super) fn active(&self) -> bool {
        !self.panes.is_empty()
    }

    /// Draw the wireframe views ahead of the normal Slate composite.
    pub(super) fn record(&self, list: &ID3D12GraphicsCommandList) {
        if self.panes.is_empty() {
            return;
        }
        let Some((_, heap)) = &self.white else { return };
        let weights = preview::FTexturePreview::weights(None);
        #[allow(unsafe_code)]
        // SAFETY: The descriptor table and constant arrays match the simple element root.
        unsafe {
            list.SetPipelineState(&self.pipeline);
            list.SetGraphicsRootSignature(&self.root);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetGraphicsRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            list.SetGraphicsRoot32BitConstants(2, 20, weights.as_ptr().cast(), 0);
        }
        for pane in &self.panes {
            pane.record(list);
        }
    }

    /// Return the packed primary sample buffer and viewport mapping for one pane.
    pub(super) fn resolve(&self, index: usize) -> Option<([u32; 6], u64)> {
        let pane = self.panes.iter().find(|pane| pane.index == index)?;
        let [l, t, w, h] = pane.rect;
        let address = pane.color.address();
        Some(([l, t, w, h, w, h], address))
    }
}

impl FWireframePane {
    /// Allocate the wireframe resolve alongside the pane state.
    fn new(rhi: &FD3D12DynamicRHI, sizes: [u32; 2]) -> Result<Self, String> {
        Ok(Self {
            color: super::resolve::FPackedSceneColor::new(rhi, sizes)
                .map_err(|e| format!("Wireframe scene color: {e}"))?,
            rect: [0; 4],
            index: 0,
            transform: [[0.; 4]; 4],
            mesh: None,
            vertices: Vec::new(),
            indices: Vec::new(),
        })
    }

    /// Keep immutable GPU addresses when only the projection or pane offset changes.
    fn update(&mut self, rhi: &FD3D12DynamicRHI, frame: &FRHIWireframe) -> Result<(), String> {
        if frame
            .transform
            .as_flattened()
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err("Non-finite wireframe projection".into());
        }
        if frame.vertices != self.vertices || frame.indices != self.indices {
            self.mesh = if frame.indices.is_empty() {
                None
            } else {
                Some(
                    FSimpleElementBuffers::new(rhi, &frame.vertices, &frame.indices)
                        .map_err(|e| format!("Wireframe mesh: {e}"))?,
                )
            };
            self.vertices.clone_from(&frame.vertices);
            self.indices.clone_from(&frame.indices);
        }
        self.index = frame.view_index;
        self.rect = frame.rect;
        self.transform = frame.transform;
        Ok(())
    }

    /// Rasterize all triangle edges without depth rejection, including occluded surfaces.
    fn record(&self, list: &ID3D12GraphicsCommandList) {
        self.color.begin(list);
        #[allow(unsafe_code)]
        // SAFETY: The two matrices match the live simple element vertex root parameters.
        unsafe {
            list.SetGraphicsRoot32BitConstants(0, 16, self.transform.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(0, 16, self.transform.as_ptr().cast(), 16);
        }
        if let Some(mesh) = &self.mesh {
            mesh.draw(list);
        }
        self.color.finish(list);
    }
}
