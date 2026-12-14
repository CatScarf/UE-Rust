use super::*;

pub(super) struct FPackedSceneColor {
    target: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    intermediate: Option<ID3D12Resource>,
    output: ID3D12Resource,
    pub(super) sizes: [u32; 2],
    pitch: u32,
}
impl FPackedSceneColor {
    /// Create a half-float target and a tightly packed shader-readable resolve buffer.
    pub(super) fn new(rhi: &FD3D12DynamicRHI, sizes: [u32; 2]) -> Result<Self, String> {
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
                .map_err(|e| format!("Create scene color target: {e}"))?;
            let target: ID3D12Resource = target.ok_or("No scene color target")?;
            let heap: ID3D12DescriptorHeap = rhi
                .device
                .CreateDescriptorHeap(&heap_desc)
                .map_err(|e| format!("Create scene color RTV: {e}"))?;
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
            .map_err(|e| format!("Scene color footprint: {e}"))?;
        let output = allocate(width * 8).map_err(|e| format!("Scene color output: {e}"))?;
        Ok(Self {
            target,
            rtv,
            intermediate,
            output,
            sizes,
            pitch,
        })
    }

    /// Borrow the packed output while the owning pass remains live.
    pub(super) fn address(&self) -> u64 {
        #[allow(unsafe_code)]
        // SAFETY: The calling pass holds this output until the frame fence.
        unsafe {
            self.output.GetGPUVirtualAddress()
        }
    }

    /// Bind the HDR surface and initialize the pane viewport.
    pub(super) fn begin(&self, list: &ID3D12GraphicsCommandList) {
        let [w, h] = self.sizes;
        #[allow(unsafe_code)]
        // SAFETY: The RTV and viewport match the live target, and their owning resources remain live.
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
        }
    }

    /// Transfer the rendered pixels to the primary shader sample buffer.
    pub(super) fn finish(&self, list: &ID3D12GraphicsCommandList) {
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
