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
    target: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    intermediate: Option<ID3D12Resource>,
    output: ID3D12Resource,
    sizes: [u32; 2],
    pitch: u32,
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
    fn white(rhi: &mut FD3D12DynamicRHI) -> Result<(FD3D12Texture, ID3D12DescriptorHeap), String> {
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
            if self.panes.get(slot).is_none_or(|p| p.sizes != [w, h]) {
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
        #[allow(unsafe_code)]
        // SAFETY: The pass owns the packed output until the frame fence.
        let address = unsafe { pane.output.GetGPUVirtualAddress() };
        Some(([l, t, w, h, w, h], address))
    }
}

impl FWireframePane {
    /// Create a half-float target and a tightly packed shader-readable resolve buffer.
    fn new(rhi: &FD3D12DynamicRHI, sizes: [u32; 2]) -> Result<Self, String> {
        let [width, height] = sizes;
        let props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width.into(),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let heap_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: 1,
            ..Default::default()
        };
        let mut target = None;
        #[allow(unsafe_code)]
        // SAFETY: The validated extent fits a single sample texture and its matching RTV.
        let (target, rtv) = unsafe {
            rhi.device
                .CreateCommittedResource(
                    &props,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    None,
                    &mut target,
                )
                .map_err(|e| format!("Create wireframe target: {e}"))?;
            let target: ID3D12Resource = target.ok_or("No wireframe target")?;
            let heap: ID3D12DescriptorHeap = rhi
                .device
                .CreateDescriptorHeap(&heap_desc)
                .map_err(|e| format!("Create wireframe RTV: {e}"))?;
            rhi.device.CreateRenderTargetView(
                &target,
                None,
                heap.GetCPUDescriptorHandleForHeapStart(),
            );
            (target, heap)
        };
        let allocate =
            |row: u32| rhi.buffer(row as usize * height as usize, D3D12_HEAP_TYPE_DEFAULT);
        let pitch = (width * 8).next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT);
        let intermediate = (width * 8 != pitch)
            .then(|| allocate(pitch))
            .transpose()
            .map_err(|e| format!("Wireframe footprint: {e}"))?;
        let output = allocate(width * 8).map_err(|e| format!("Wireframe output: {e}"))?;
        Ok(Self {
            target,
            rtv,
            intermediate,
            output,
            sizes,
            pitch,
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
        let [w, h] = self.sizes;
        #[allow(unsafe_code)]
        // SAFETY: The RTV and viewport match the live target, and the transform spans sixteen floats.
        unsafe {
            let rtv = self.rtv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.ClearRenderTargetView(rtv, &[0., 0., 0., 1.], None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            }]);
            list.SetGraphicsRoot32BitConstants(0, 16, self.transform.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(0, 16, self.transform.as_ptr().cast(), 16);
        }
        if let Some(mesh) = &self.mesh {
            mesh.draw(list);
        }
        FD3D12DynamicRHI::transition(
            list,
            &self.target,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        self.pack(list);
        FD3D12DynamicRHI::transition(
            list,
            &self.target,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
    }

    /// Strip transfer padding on the GPU before the existing primary sample lookup.
    fn pack(&self, list: &ID3D12GraphicsCommandList) {
        let [width, height] = self.sizes;
        let linear = self.intermediate.as_ref().unwrap_or(&self.output);
        let src = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(self.target.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let dst = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(linear.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                        Width: width,
                        Height: height,
                        Depth: 1,
                        RowPitch: self.pitch,
                    },
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The linear buffer covers the complete aligned footprint and promotes to COPY_DEST.
        unsafe {
            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
        }
        drop(ManuallyDrop::into_inner(src.pResource));
        drop(ManuallyDrop::into_inner(dst.pResource));
        if let Some(staging) = &self.intermediate {
            FD3D12DynamicRHI::transition(
                list,
                staging,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            );
            let row = u64::from(width) * 8;
            for y in 0..u64::from(height) {
                #[allow(unsafe_code)]
                // SAFETY: Both offsets address matching rows of the padded and tight allocations.
                unsafe {
                    list.CopyBufferRegion(
                        &self.output,
                        y * row,
                        staging,
                        y * u64::from(self.pitch),
                        row,
                    );
                }
            }
        }
        FD3D12DynamicRHI::transition(
            list,
            &self.output,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
    }
}
