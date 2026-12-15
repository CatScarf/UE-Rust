use super::*;

pub(super) struct FSceneTextures {
    pub color: resolve::FPackedSceneColor,
    pub(super) shadow: Option<shadow_depth::FShadowDepthAtlas>,
    pub(super) images: [ID3D12Resource; 9],
    pub(super) depth: ID3D12Resource,
    translucent_dsv: D3D12_CPU_DESCRIPTOR_HANDLE,
    pub(super) near_clip: f32,
    selection_dsv: D3D12_CPU_DESCRIPTOR_HANDLE,
    _selection_depth: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    dsv: ID3D12DescriptorHeap,
    srv: ID3D12DescriptorHeap,
    rtv_stride: usize,
    srv_stride: u64,
}

impl FSceneTextures {
    pub(super) const DEFERRED: [usize; 6] = [0, 1, 2, 5, Self::CUSTOM_DATA, Self::PRIMITIVE_ID];
    const PRIMITIVE_ID: usize = 4;
    const CUSTOM_DATA: usize = 8;
    pub(super) const SAMPLED: [usize; 6] = [0, 1, 2, 5, 6, 7];
    pub(super) const SELECTION: usize = 7;
    pub(super) const TRANSLUCENCY: usize = 6;
    pub(super) const FORMATS: [DXGI_FORMAT; 9] = [
        DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_R8G8B8A8_UNORM,
    ];

    /// Allow display-encoded targets to be sampled without applying a second gamma conversion.
    fn image(
        device: &ID3D12Device,
        [width, height]: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Result<ID3D12Resource, String> {
        let storage = if format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
            DXGI_FORMAT_R8G8B8A8_TYPELESS
        } else {
            format
        };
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
            Format: storage,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let mut image = None;
        #[allow(unsafe_code)]
        // SAFETY: The caller has checked the dimensions and owns the output resource.
        unsafe {
            device.CreateCommittedResource(
                &props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                None,
                &mut image,
            )
        }
        .map_err(|e| format!("Create GBuffer target {format:?}: {e}"))?;
        image.ok_or_else(|| "Missing GBuffer target".into())
    }

    /// Allocate the legacy GBuffer A/B/C targets, a scalar display conversion and shared depth.
    pub(super) fn new(rhi: &FD3D12DynamicRHI, size: [u32; 2]) -> Result<Self, String> {
        let device = &rhi.device;
        let color = resolve::FPackedSceneColor::new(rhi, size)
            .map_err(|e| format!("GBuffer scene color: {e}"))?;
        let selection_depth = hit_proxy::FSelectionTargets::depth(device, size)
            .map_err(|e| format!("Editor depth: {e}"))?;
        let depth =
            hit_proxy::FSelectionTargets::depth_texture(device, size, DXGI_FORMAT_R32_TYPELESS)
                .map_err(|e| format!("GBuffer depth: {e}"))?;
        let heap = |kind, count, flags| -> Result<ID3D12DescriptorHeap, String> {
            let desc = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: count,
                Flags: flags,
                NodeMask: 0,
            };
            #[allow(unsafe_code)]
            // SAFETY: Counts match the view arrays and only the SRV table is shader-visible.
            unsafe { device.CreateDescriptorHeap(&desc) }
                .map_err(|e| format!("Create GBuffer heap: {e}"))
        };
        let rtv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            Self::FORMATS.len() as u32 + 1,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("GBuffer RTV: {e}"))?;
        let dsv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            3,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("GBuffer DSV: {e}"))?;
        let srv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            19,
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
        )
        .map_err(|e| format!("GBuffer SRV: {e}"))?;
        let [
            a,
            b,
            c,
            display,
            primitive_id,
            emissive,
            translucency,
            selection,
            custom,
        ] = Self::FORMATS.map(|format| Self::image(device, size, format));
        let images = [
            a.map_err(|e| format!("GBuffer A: {e}"))?,
            b.map_err(|e| format!("GBuffer B: {e}"))?,
            c.map_err(|e| format!("GBuffer C: {e}"))?,
            display.map_err(|e| format!("Display conversion: {e}"))?,
            primitive_id.map_err(|e| format!("Deferred primitive index: {e}"))?,
            emissive.map_err(|e| format!("Deferred emission: {e}"))?,
            translucency.map_err(|e| format!("Deferred translucency: {e}"))?,
            selection.map_err(|e| format!("Editor selection depth: {e}"))?,
            custom.map_err(|e| format!("Deferred custom data: {e}"))?,
        ];
        #[allow(unsafe_code)]
        // SAFETY: All resources and their typed descriptor slots belong to this device.
        let (rtv_stride, srv_stride, selection_dsv, translucent_dsv) = unsafe {
            let mut slot = dsv.GetCPUDescriptorHandleForHeapStart();
            let depth_view = D3D12_DEPTH_STENCIL_VIEW_DESC {
                Format: DXGI_FORMAT_D32_FLOAT,
                ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            device.CreateDepthStencilView(&depth, Some(&depth_view), slot);
            slot.ptr +=
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_DSV) as usize;
            device.CreateDepthStencilView(&selection_depth, None, slot);
            let selection = slot;
            slot.ptr +=
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_DSV) as usize;
            let read_only = D3D12_DEPTH_STENCIL_VIEW_DESC {
                Flags: D3D12_DSV_FLAG_READ_ONLY_DEPTH,
                ..depth_view
            };
            device.CreateDepthStencilView(&depth, Some(&read_only), slot);
            (
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize,
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                    as u64,
                selection,
                slot,
            )
        };
        let result = Self {
            shadow: None,
            color,
            images,
            depth,
            near_clip: 0.,
            selection_dsv,
            translucent_dsv,
            _selection_depth: selection_depth,
            rtv,
            dsv,
            srv,
            rtv_stride,
            srv_stride,
        };
        let table = rhi
            .preintegrated_gf
            .as_ref()
            .ok_or("Missing BRDF system texture")?;
        result.init_views(device, &table.resource, rhi.blue_noise.as_ref());
        Ok(result)
    }

    /// Expose reversed-Z samples without changing the depth allocation.
    pub(super) fn depth_view() -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        }
    }

    /// Use linear shader views for packed normal, material and display-encoded samples.
    fn init_views(
        &self,
        device: &ID3D12Device,
        gf: &ID3D12Resource,
        noise: Option<&FD3D12Texture>,
    ) {
        let depth_view = Self::depth_view();
        #[allow(unsafe_code)]
        // SAFETY: The device owns the lookup and depth textures for the entire lifetime of this heap.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            let mut system = slot;
            system.ptr += 17 * self.srv_stride as usize;
            device.CreateShaderResourceView(gf, None, system);
            system.ptr += self.srv_stride as usize;
            let mut noise_view = Self::depth_view();
            noise_view.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
            device.CreateShaderResourceView(noise.map(|t| &t.resource), Some(&noise_view), system);
            slot.ptr += (4 + Self::SAMPLED.len()) * self.srv_stride as usize;
            device.CreateShaderResourceView(&self.depth, Some(&depth_view), slot);
            slot.ptr += self.srv_stride as usize;
            shadow_depth::FShadowDepthAtlas::install(None, device, slot);
            // Keep optional entries initialized on resource binding tier one.
            let (mut ray_slot, stride) = self.ray_views();
            for _ in 0..2 {
                device.CreateShaderResourceView(None, Some(&depth_view), ray_slot);
                ray_slot.ptr += stride;
            }
        }
        for (index, resource) in self.images.iter().enumerate() {
            let format = Self::FORMATS[index];
            let rtv = D3D12_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_RTV::default(),
                },
            };
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: if format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
                    DXGI_FORMAT_R8G8B8A8_UNORM
                } else {
                    format
                },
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
            // SAFETY: Each view references an allocated slot with its resource-compatible format.
            unsafe {
                let mut handle = self.srv.GetCPUDescriptorHandleForHeapStart();
                handle.ptr += index * self.srv_stride as usize;
                if index == Self::PRIMITIVE_ID {
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + 16 * self.srv_stride as usize;
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                if index == Self::CUSTOM_DATA {
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + 12 * self.srv_stride as usize;
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                if index < 4 {
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                if let Some(slot) = Self::SAMPLED.iter().position(|&i| i == index) {
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + (4 + slot) * self.srv_stride as usize;
                    let mut linear = srv;
                    linear.Format = format;
                    device.CreateShaderResourceView(resource, Some(&linear), handle);
                }
                if index == 3 {
                    let mut linear = rtv;
                    linear.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
                    device.CreateRenderTargetView(
                        resource,
                        Some(&linear),
                        self.target(Self::FORMATS.len()),
                    );
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + 13 * self.srv_stride as usize;
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                device.CreateRenderTargetView(resource, Some(&rtv), self.target(index));
            }
        }
    }

    /// Keep a shadow target across camera updates while its layout remains compatible.
    pub(super) fn prepare_shadow(
        &mut self,
        device: &ID3D12Device,
        extent: [u32; 2],
    ) -> Result<(), String> {
        if self.shadow.as_ref().map_or([0, 0], |s| s.size) == extent {
            return Ok(());
        }
        let next = if extent == [0, 0] {
            None
        } else {
            Some(
                shadow_depth::FShadowDepthAtlas::new(device, extent)
                    .map_err(|e| format!("Prepare shadow texture: {e}"))?,
            )
        };
        #[allow(unsafe_code)]
        // SAFETY: Slot eleven follows the seven deferred inputs and the last submission completed.
        let mut slot = unsafe { self.srv.GetCPUDescriptorHandleForHeapStart() };
        slot.ptr += 11 * self.srv_stride as usize;
        shadow_depth::FShadowDepthAtlas::install(next.as_ref(), device, slot);
        self.shadow = next;
        Ok(())
    }

    /// Offset by the device's actual RTV descriptor size.
    fn target(&self, index: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        #[allow(unsafe_code)]
        // SAFETY: All private callers use a valid attachment index.
        let mut handle = unsafe { self.rtv.GetCPUDescriptorHandleForHeapStart() };
        handle.ptr += index * self.rtv_stride;
        handle
    }

    /// Use reversed-Z for the normal pass and retain its depth for the property passes.
    pub(super) fn bind(&self, list: &ID3D12GraphicsCommandList, index: usize) {
        let rtv = self.target(index);
        let [w, h] = self.color.sizes;
        #[allow(unsafe_code)]
        // SAFETY: Matched extents and sample counts are guaranteed at allocation.
        unsafe {
            let dsv = self.dsv.GetCPUDescriptorHandleForHeapStart();
            if index < 3 {
                list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
            }
            list.OMSetRenderTargets(
                1,
                Some(&rtv),
                false,
                if index < 3 { Some(&dsv) } else { None },
            );
            list.ClearRenderTargetView(rtv, &[0.; 4], None);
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

    /// Bind the packed GBuffer, HDR emission and primitive index to the same depth test.
    pub(super) fn bind_deferred(&self, list: &ID3D12GraphicsCommandList) {
        let handles = Self::DEFERRED.map(|i| self.target(i));
        self.bind(list, 1);
        #[allow(unsafe_code)]
        // SAFETY: Six independent RTV handles refer to matching attachments and a shared depth extent.
        unsafe {
            let depth = self.dsv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(
                handles.len() as u32,
                Some(handles.as_ptr()),
                false,
                Some(&depth),
            );
            for (slot, rtv) in handles.into_iter().enumerate() {
                if slot != 1 {
                    list.ClearRenderTargetView(rtv, &[0.; 4], None);
                }
            }
        }
    }

    /// Reuse the diagnostic display attachment while the deferred pass holds read-only depth.
    pub(super) fn bind_editor(&self, list: &ID3D12GraphicsCommandList) {
        let target = self.target(Self::FORMATS.len());
        #[allow(unsafe_code)]
        // SAFETY: The typeless display texture accepts a linear RTV and matches the depth extent.
        unsafe {
            list.OMSetRenderTargets(1, Some(&target), false, Some(&self.translucent_dsv));
            list.ClearRenderTargetView(target, &[0.; 4], None);
        }
    }

    /// Render selected geometry independently of visible opaque depth.
    pub(super) fn bind_selection(&self, list: &ID3D12GraphicsCommandList) {
        let target = self.target(Self::SELECTION);
        #[allow(unsafe_code)]
        // SAFETY: The selection DSV and RTV have identical extents and independent storage.
        unsafe {
            let depth = self.selection_dsv;
            list.OMSetRenderTargets(1, Some(&target), false, Some(&depth));
            list.ClearRenderTargetView(target, &[0.; 4], None);
            list.ClearDepthStencilView(depth, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
        }
    }

    /// Preserve opaque depth and accumulate radiance with remaining light transmission in alpha.
    pub(super) fn bind_translucency(&self, list: &ID3D12GraphicsCommandList) {
        let target = self.target(Self::TRANSLUCENCY);
        FD3D12DynamicRHI::transition(
            list,
            &self.depth,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
            Self::TRANSLUCENT_DEPTH,
        );
        #[allow(unsafe_code)]
        // SAFETY: Both views share the BasePass extent and remain alive through command execution.
        unsafe {
            list.OMSetRenderTargets(1, Some(&target), false, Some(&self.translucent_dsv));
            list.ClearRenderTargetView(target, &[0., 0., 0., 1.], None);
        }
    }

    const TRANSLUCENT_DEPTH: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(
        D3D12_RESOURCE_STATE_DEPTH_READ.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0,
    );

    /// Restore the depth state expected by deferred resolve and the next frame.
    pub(super) fn finish_translucency(&self, list: &ID3D12GraphicsCommandList) {
        FD3D12DynamicRHI::transition(
            list,
            &self.depth,
            Self::TRANSLUCENT_DEPTH,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        );
    }

    /// Make the attachments shader-readable for one deferred dispatch and restore them afterwards.
    pub(super) fn transition_deferred(&self, list: &ID3D12GraphicsCommandList, read: bool) {
        let mut before = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let mut after = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        if !read {
            std::mem::swap(&mut before, &mut after);
        }
        let (from, to) = if read {
            (D3D12_RESOURCE_STATE_DEPTH_WRITE, after)
        } else {
            (before, D3D12_RESOURCE_STATE_DEPTH_WRITE)
        };
        if let Some(shadow) = &self.shadow {
            shadow.transition(list, read)
        }
        FD3D12DynamicRHI::transition(list, &self.depth, from, to);
        for index in Self::DEFERRED
            .into_iter()
            .chain([Self::TRANSLUCENCY, Self::SELECTION, 3])
        {
            FD3D12DynamicRHI::transition(list, &self.images[index], before, after);
        }
    }

    /// Reserve adjacent descriptors for the TLAS and original material addresses.
    pub(super) fn ray_views(&self) -> (D3D12_CPU_DESCRIPTOR_HANDLE, usize) {
        #[allow(unsafe_code)]
        // SAFETY: Slots fourteen and fifteen are reserved for DXR in the deferred descriptor table.
        let mut slot = unsafe { self.srv.GetCPUDescriptorHandleForHeapStart() };
        slot.ptr += 14 * self.srv_stride as usize;
        (slot, self.srv_stride as usize)
    }

    /// Rebind retained shader views after switching compute signatures.
    pub(super) fn sample_deferred(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: Slots four through ten hold the retained MRT shader views for root table seven.
        unsafe {
            let mut handle = self.srv.GetGPUDescriptorHandleForHeapStart();
            handle.ptr += 4 * self.srv_stride;
            list.SetDescriptorHeaps(&[Some(self.srv.clone())]);
            list.SetComputeRootDescriptorTable(7, handle);
            handle.ptr += 7 * self.srv_stride;
            list.SetComputeRootDescriptorTable(13, handle);
            list.SetComputeRoot32BitConstant(10, self.near_clip.to_bits(), 0);
        }
    }

    /// Sample one completed attachment and restore it for the next geometry pass.
    pub(super) fn sample(
        &self,
        list: &ID3D12GraphicsCommandList,
        index: usize,
        quad: &simple::FSimpleElementBuffers,
    ) {
        let image = &self.images[index];
        FD3D12DynamicRHI::transition(
            list,
            image,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: The selected SRV is in the bound heap and remains immutable through submission.
        unsafe {
            let mut handle = self.srv.GetGPUDescriptorHandleForHeapStart();
            handle.ptr += self.srv_stride * index as u64;
            list.SetDescriptorHeaps(&[Some(self.srv.clone())]);
            list.SetGraphicsRootDescriptorTable(1, handle);
        }
        quad.draw(list);
        FD3D12DynamicRHI::transition(
            list,
            image,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
    }
}
