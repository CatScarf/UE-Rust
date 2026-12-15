use super::*;

pub(super) struct FShadowDepthAtlas {
    pub(super) resource: ID3D12Resource,
    heap: ID3D12DescriptorHeap,
    pub(super) size: [u32; 2],
}

impl FShadowDepthAtlas {
    /// Allocate a typeless texture with compatible reversed-depth and float sampling views.
    pub(super) fn new(device: &ID3D12Device, size: [u32; 2]) -> Result<Self, String> {
        if size.contains(&0) || size.iter().any(|&n| n > 16384) {
            return Err(format!("Invalid local shadow extent {size:?}"));
        }
        let resource =
            hit_proxy::FSelectionTargets::depth_texture(device, size, DXGI_FORMAT_R32_TYPELESS)
                .map_err(|e| format!("Allocate local shadow atlas {size:?}: {e}"))?;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        let view = D3D12_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT_D32_FLOAT,
            ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The descriptor heap owns one DSV and the resource permits this depth format.
        let heap = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Create shadow DSV heap: {e}"))?;
            device.CreateDepthStencilView(
                &resource,
                Some(&view),
                heap.GetCPUDescriptorHandleForHeapStart(),
            );
            heap
        };
        Ok(Self {
            resource,
            heap,
            size,
        })
    }

    /// Populate a float SRV or a typed null view when all shadow lights are disabled.
    pub(super) fn install(
        atlas: Option<&Self>,
        device: &ID3D12Device,
        handle: D3D12_CPU_DESCRIPTOR_HANDLE,
    ) {
        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The caller reserves this descriptor in the deferred shader-visible heap.
        unsafe {
            device.CreateShaderResourceView(atlas.map(|a| &a.resource), Some(&view), handle)
        }
    }

    /// Expose the depth handle for passes attaching color outputs alongside it.
    pub(super) fn depth_handle(&self) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        #[allow(unsafe_code)]
        // SAFETY: The depth atlas retains its single populated descriptor.
        unsafe {
            self.heap.GetCPUDescriptorHandleForHeapStart()
        }
    }

    /// Bind the atlas without invalidating unaffected local lights.
    pub(super) fn begin(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: The DSV remains in depth-write state until the deferred dispatch.
        unsafe {
            let handle = self.heap.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(0, None, false, Some(&handle));
        }
    }

    /// Restrict writes to the face allocated by the shadow layout.
    pub(super) fn viewport(
        &self,
        list: &ID3D12GraphicsCommandList,
        [x, y, size]: [u32; 3],
    ) -> Result<(), String> {
        if size == 0
            || x.saturating_add(size) > self.size[0]
            || y.saturating_add(size) > self.size[1]
        {
            return Err(format!(
                "Shadow tile {x},{y} width {size} exceeds {:?}",
                self.size
            ));
        }
        let viewport = D3D12_VIEWPORT {
            TopLeftX: x as f32,
            TopLeftY: y as f32,
            Width: size as f32,
            Height: size as f32,
            MinDepth: 0.,
            MaxDepth: 1.,
        };
        let scissor = RECT {
            left: x as i32,
            top: y as i32,
            right: (x + size) as i32,
            bottom: (y + size) as i32,
        };
        #[allow(unsafe_code)]
        // SAFETY: Both rectangles are bounded by the retained depth target.
        unsafe {
            let handle = self.heap.GetCPUDescriptorHandleForHeapStart();
            list.ClearDepthStencilView(handle, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[scissor]);
            list.RSSetViewports(&[viewport]);
            list.RSSetScissorRects(&[scissor]);
        }
        Ok(())
    }

    /// Synchronize hardware depth writes with deferred shadow sampling.
    pub(super) fn transition(&self, list: &ID3D12GraphicsCommandList, read: bool) {
        let depth = D3D12_RESOURCE_STATE_DEPTH_WRITE;
        let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let (before, after) = if read { (depth, srv) } else { (srv, depth) };
        FD3D12DynamicRHI::transition(list, &self.resource, before, after);
    }
}
