use super::*;
use rhi::FRHIHitProxyPass;

pub(super) struct FHitProxyPipeline {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    white: Option<FD3D12Texture>,
}

pub(super) struct FSelectionTargets {
    color: ID3D12Resource,
    _depth: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    dsv: ID3D12DescriptorHeap,
    srv: ID3D12DescriptorHeap,
    readback: ID3D12Resource,
    pitch: u32,
}

use super::simple::FSimpleElementBuffers;

impl FHitProxyPipeline {
    /// Pair the mounted simple element shaders with the hardware reversed-Z test.
    pub(super) fn new(device: &ID3D12Device, code: &[Vec<u8>; 2]) -> Result<Self, String> {
        let root = FSimpleElementBuffers::signature(device, false)
            .map_err(|e| format!("Selection signature: {e}"))?;
        let elements = FSimpleElementBuffers::layout();
        let pipeline =
            FD3D12DynamicRHI::graphics_pipeline(device, &root, &code[0], &code[1], |desc| {
                desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                    pInputElementDescs: elements.as_ptr(),
                    NumElements: elements.len() as u32,
                };
                desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                desc.DepthStencilState.DepthEnable = TRUE;
                desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
                desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
            })
            .map_err(|e| format!("Depth-tested simple elements: {e}"))?;
        Ok(Self {
            root,
            pipeline,
            white: None,
        })
    }

    /// Read back only the requested rectangle without touching presentation or scene history.
    pub(super) fn draw(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        pass: &FRHIHitProxyPass<'_>,
    ) -> Result<Vec<u8>, String> {
        pass.validate()
            .map_err(|e| format!("Validate hit proxies: {e}"))?;
        if self.white.is_none() {
            self.white = Some(
                rhi.create_texture_2d([1, 1], &[&[255; 4]])
                    .map_err(|e| format!("Opaque coverage texture: {e}"))?,
            );
        }
        let white = self
            .white
            .as_ref()
            .ok_or("Missing opaque selection coverage")?;
        let buffers = FSimpleElementBuffers::new(rhi, pass.vertices, pass.indices)
            .map_err(|e| format!("Simple element buffers: {e}"))?;
        let targets = FSelectionTargets::new(rhi, pass.extent, white)
            .map_err(|e| format!("Selection surfaces: {e}"))?;
        rhi.texture_commands(|list| {
            targets.begin(list, pass.extent);
            #[allow(unsafe_code)]
            // SAFETY: The signature and descriptors match the shaders and all objects survive the fence.
            unsafe {
                list.SetPipelineState(&self.pipeline);
                list.SetGraphicsRootSignature(&self.root);
                list.SetGraphicsRoot32BitConstants(0, 16, pass.transform.as_ptr().cast(), 0);
                list.SetGraphicsRoot32BitConstants(0, 16, pass.transform.as_ptr().cast(), 16);
                list.SetDescriptorHeaps(&[Some(targets.srv.clone())]);
                list.SetGraphicsRootDescriptorTable(
                    1,
                    targets.srv.GetGPUDescriptorHandleForHeapStart(),
                );
            }
            buffers.draw(list);
            FD3D12DynamicRHI::transition(
                list,
                &targets.color,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            );
            FD3D12DynamicRHI::copy(
                list,
                &targets.color,
                &targets.readback,
                pass.extent.into(),
                targets.pitch,
            );
        })
        .map_err(|e| format!("Submit selection: {e}"))?;
        FD3D12DynamicRHI::read_bgra(&targets.readback, pass.extent, targets.pitch)
            .map_err(|e| format!("Selection pixels: {e}"))
    }
}

impl FSelectionTargets {
    /// Create a matching single-sample D32 surface for the selection rectangle.
    pub(super) fn depth(device: &ID3D12Device, size: [u32; 2]) -> Result<ID3D12Resource, String> {
        Self::depth_texture(device, size, DXGI_FORMAT_D32_FLOAT)
            .map_err(|e| format!("Allocate selection depth: {e}"))
    }

    /// Allocate typeless storage when a depth surface will also be sampled as R32_FLOAT.
    pub(super) fn depth_texture(
        device: &ID3D12Device,
        [width, height]: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Result<ID3D12Resource, String> {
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
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            ..Default::default()
        };
        let mut out = None;
        #[allow(unsafe_code)]
        // SAFETY: Extent validation precedes this allocation and both descriptors are live.
        unsafe {
            device.CreateCommittedResource(
                &props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_DEPTH_WRITE,
                None,
                &mut out,
            )
        }
        .map_err(|e| format!("Create selection depth: {e}"))?;
        out.ok_or_else(|| "Missing selection depth".into())
    }

    /// Allocate transient descriptors and a pitch-aligned color readback.
    fn new(
        rhi: &FD3D12DynamicRHI,
        extent: [u32; 2],
        coverage: &FD3D12Texture,
    ) -> Result<Self, String> {
        let device = &rhi.device;
        let color = Presentation::offscreen(device, extent.into())
            .map_err(|e| format!("Selection target: {e}"))?
            .current()
            .map_err(|e| format!("Selection image: {e}"))?;
        let depth = Self::depth(device, extent).map_err(|e| format!("Selection depth: {e}"))?;
        let heap = |kind, flags| -> Result<ID3D12DescriptorHeap, String> {
            let desc = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: 1,
                Flags: flags,
                NodeMask: 0,
            };
            #[allow(unsafe_code)]
            // SAFETY: Only the shader resource heap is made shader-visible.
            unsafe { device.CreateDescriptorHeap(&desc) }
                .map_err(|e| format!("Selection heap: {e}"))
        };
        let rtv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("Selection RTV: {e}"))?;
        let dsv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("Selection DSV: {e}"))?;
        let srv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
        )
        .map_err(|e| format!("Coverage SRV: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: Each heap contains one matching descriptor and all three resources have typed formats.
        unsafe {
            device.CreateRenderTargetView(&color, None, rtv.GetCPUDescriptorHandleForHeapStart());
            device.CreateDepthStencilView(&depth, None, dsv.GetCPUDescriptorHandleForHeapStart());
            device.CreateShaderResourceView(
                &coverage.resource,
                None,
                srv.GetCPUDescriptorHandleForHeapStart(),
            );
        }
        let pitch = (extent[0] * 4).next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT);
        let readback = rhi
            .buffer((pitch * extent[1]) as usize, D3D12_HEAP_TYPE_READBACK)
            .map_err(|e| format!("Selection readback: {e}"))?;
        Ok(Self {
            color,
            _depth: depth,
            rtv,
            dsv,
            srv,
            readback,
            pitch,
        })
    }

    /// Clear identifier zero and the far depth before drawing the cropped projection.
    fn begin(&self, list: &ID3D12GraphicsCommandList, [w, h]: [u32; 2]) {
        FD3D12DynamicRHI::transition(
            list,
            &self.color,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        #[allow(unsafe_code)]
        // SAFETY: Surface lifetimes cover the list and viewport dimensions equal their extents.
        unsafe {
            let rtv = self.rtv.GetCPUDescriptorHandleForHeapStart();
            let dsv = self.dsv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            list.ClearRenderTargetView(rtv, &[0.; 4], None);
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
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
        }
    }
}
