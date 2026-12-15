use super::*;

pub(super) struct FSceneTextures {
    pub color: resolve::FPackedSceneColor,
    pub(super) shadow: Option<shadow_depth::FShadowDepthAtlas>,
    pub(super) images: [ID3D12Resource; 9],
    sky_view: Option<ID3D12Resource>,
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
    surface_cache: Option<[ID3D12Resource; 13]>,
}

impl FSceneTextures {
    const SKY_VIEW_EXTENT: [u32; 2] = [192, 104];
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

    /// Allocate an attachment that never receives compute writes.
    fn image(
        device: &ID3D12Device,
        size: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Result<ID3D12Resource, String> {
        Self::create_image(
            device,
            size,
            format,
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        )
        .map_err(|e| format!("Allocate render target: {e}"))
    }

    /// Preserve typed UAV access for persistent lighting and typeless display views.
    fn create_image(
        device: &ID3D12Device,
        [width, height]: [u32; 2],
        format: DXGI_FORMAT,
        flags: D3D12_RESOURCE_FLAGS,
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
            Flags: flags,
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
            54,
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
        let sky_view = rhi
            .sky_view_pipeline
            .as_ref()
            .map(|_| {
                Self::create_image(
                    device,
                    Self::SKY_VIEW_EXTENT,
                    DXGI_FORMAT_R11G11B10_FLOAT,
                    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                        | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                )
            })
            .transpose()
            .map_err(|e| format!("Allocate sky view LUT: {e}"))?;
        let result = Self {
            sky_view,
            shadow: None,
            surface_cache: None,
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

    /// Publish the physical atlas after the previous frame has retired.
    pub(super) fn set_surface_cache(
        &mut self,
        device: &ID3D12Device,
        atlas: Option<&FSurfaceCacheAtlas>,
    ) {
        self.surface_cache = atlas.map(|a| a.images.clone());
        #[allow(unsafe_code)]
        // SAFETY: The 54-slot heap retains the complete atlas set, including null views for empty scenes.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            slot.ptr += 19 * self.srv_stride as usize;
            for (i, format) in FSurfaceCacheAtlas::FORMATS.into_iter().enumerate() {
                let mut desc = Self::depth_view();
                desc.Format = format;
                device.CreateShaderResourceView(
                    self.surface_cache.as_ref().map(|layers| &layers[i]),
                    Some(&desc),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            slot.ptr += 5 * self.srv_stride as usize;
            let mut desc = Self::depth_view();
            desc.Format = DXGI_FORMAT_R11G11B10_FLOAT;
            for index in [5, 4] {
                device.CreateShaderResourceView(
                    self.surface_cache.as_ref().map(|a| &a[index]),
                    Some(&desc),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: desc.Format,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV::default(),
                },
            };
            for index in [4, 5] {
                device.CreateUnorderedAccessView(
                    self.surface_cache.as_ref().map(|a| &a[index]),
                    None,
                    Some(&uav),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            slot.ptr += 6 * self.srv_stride as usize;
            for index in [6, 8, 9, 10, 11, 12] {
                desc.Format = FSurfaceCacheAtlas::RADIOSITY_FORMATS[index - 6];
                device.CreateShaderResourceView(
                    self.surface_cache.as_ref().map(|layers| &layers[index]),
                    Some(&desc),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            let mut lighting_view = uav;
            for (offset, format) in FSurfaceCacheAtlas::RADIOSITY_FORMATS
                .into_iter()
                .enumerate()
            {
                lighting_view.Format = format;
                device.CreateUnorderedAccessView(
                    self.surface_cache
                        .as_ref()
                        .map(|layers| &layers[offset + 6]),
                    None,
                    Some(&lighting_view),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            FCardRadiosityDispatch::bind(
                device,
                atlas.map(|a| &a.dispatch),
                slot,
                self.srv_stride as usize,
            );
        }
    }

    /// Bind filtered optical tables after the surface lighting UAV range.
    pub(super) fn set_atmosphere_luts(
        &self,
        device: &ID3D12Device,
        luts: &[Option<texture::FAtmosphereLut>; 2],
    ) {
        let mut desc = Self::depth_view();
        desc.Format = DXGI_FORMAT_R11G11B10_FLOAT;
        #[allow(unsafe_code)]
        // SAFETY: Slots 32 through 37 hold the three atmosphere inputs and matching outputs.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            slot.ptr += 32 * self.srv_stride as usize;
            for lut in luts {
                let image = lut.as_ref().map(|entry| &entry.image.resource);
                device.CreateShaderResourceView(image, Some(&desc), slot);
                slot.ptr += self.srv_stride as usize;
            }
            device.CreateShaderResourceView(self.sky_view.as_ref(), Some(&desc), slot);
            slot.ptr += self.srv_stride as usize;
            let target = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: desc.Format,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV::default(),
                },
            };
            device.CreateUnorderedAccessView(self.sky_view.as_ref(), None, Some(&target), slot);
            for lut in luts {
                slot.ptr += self.srv_stride as usize;
                let image = lut.as_ref().map(|entry| &entry.image.resource);
                device.CreateUnorderedAccessView(image, None, Some(&target), slot);
            }
        }
    }

    /// Keep LUT pre-exposure independent from the root SRV reused by reflections and fog.
    pub(super) fn set_sky_history(
        &self,
        device: &ID3D12Device,
        history: Option<(&ID3D12Resource, u64)>,
    ) {
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    FirstElement: history.map_or(0, |(_, index)| index),
                    NumElements: 1,
                    ..Default::default()
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The last descriptor names a retained pair of floats or a zero-reading null buffer.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            slot.ptr += 53 * self.srv_stride as usize;
            device.CreateShaderResourceView(history.map(|(buffer, _)| buffer), Some(&desc), slot);
        }
    }

    /// Integrate the local horizon table and make it available to subsequent lighting passes.
    pub(super) fn render_sky_view(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &ID3D12PipelineState,
        capture: bool,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let target = self.sky_view.as_ref().ok_or("Missing sky view target")?;
        let [width, height] = Self::SKY_VIEW_EXTENT;
        let (event, name) = if capture {
            (
                "Scene/SkyAtmosphere/RenderRealTimeSkyCapture",
                "SkyAtmosphere.RealTimeSkyCapViewLut",
            )
        } else {
            (
                "Scene/SkyAtmosphere/RenderSkyViewLut",
                "SkyAtmosphere.SkyViewLut",
            )
        };
        dump.begin(
            event,
            &[
                "SkyAtmosphere.TransmittanceLut",
                "SkyAtmosphere.MultiScatteredLuminanceLut",
            ],
        );
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        #[allow(unsafe_code)]
        // SAFETY: The scene descriptor table binds the retained view UAV and both optical SRVs.
        unsafe {
            list.SetPipelineState(pipeline);
            list.SetComputeRoot32BitConstant(14, u32::from(capture), 11);
            list.Dispatch(width.div_ceil(8), height.div_ceil(8), 1);
            list.SetComputeRoot32BitConstant(14, 0, 11);
        }
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        dump.end();
        dump.texture(name, target, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)
            .map_err(|e| format!("Capture sky view table: {e}"))
    }

    /// Restore the sky table to its initial state for the next view.
    pub(super) fn finish_sky_view(&self, list: &ID3D12GraphicsCommandList) {
        if let Some(target) = &self.sky_view {
            FD3D12DynamicRHI::transition(
                list,
                target,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            );
        }
    }

    /// Expose card and mesh rows as structured float4 data and the address maps as byte buffers.
    pub(super) fn set_card_tables(
        &self,
        device: &ID3D12Device,
        scene: &ID3D12Resource,
        ranges: [[usize; 2]; 5],
    ) -> Result<(), String> {
        #[allow(unsafe_code)]
        // SAFETY: Only descriptor metadata is read from the live device buffer.
        let (capacity, mut slot) = unsafe {
            (
                scene.GetDesc().Width,
                self.srv.GetCPUDescriptorHandleForHeapStart(),
            )
        };
        slot.ptr += 23 * self.srv_stride as usize;
        for (i, [row, count]) in ranges.into_iter().enumerate() {
            let raw = i >= 2;
            let stride = if raw { 4u64 } else { 16 };
            let offset = (row as u64)
                .checked_mul(16)
                .ok_or("Card table offset overflow")?;
            let len = u32::try_from(count)
                .map_err(|e| format!("Card table {i} exceeds SRV length: {e}"))?;
            if offset > capacity || u64::from(len) * stride > capacity - offset {
                return Err(format!(
                    "Card table {i} exceeds scene allocation at {offset} with {len} elements"
                ));
            }
            let buffer = D3D12_BUFFER_SRV {
                FirstElement: offset / stride,
                NumElements: len.max(1),
                StructureByteStride: if raw { 0 } else { 16 },
                Flags: if raw {
                    D3D12_BUFFER_SRV_FLAG_RAW
                } else {
                    D3D12_BUFFER_SRV_FLAG_NONE
                },
            };
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: if raw {
                    DXGI_FORMAT_R32_TYPELESS
                } else {
                    DXGI_FORMAT_UNKNOWN
                },
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: buffer },
            };
            #[allow(unsafe_code)]
            // SAFETY: Slots 23 through 27 use validated ranges of the retained scene or typed null descriptors.
            unsafe {
                device.CreateShaderResourceView((len != 0).then_some(scene), Some(&desc), slot);
            }
            slot.ptr += self.srv_stride as usize;
        }
        Ok(())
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
        if let Some(layers) = &self.surface_cache {
            for layer in layers {
                FD3D12DynamicRHI::transition(list, layer, before, after);
            }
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

pub(super) struct FCardCaptureAtlas {
    pub(super) size: [u32; 2],
    pub(super) images: [ID3D12Resource; 3],
    pub(super) depth: shadow_depth::FShadowDepthAtlas,
    rtv: ID3D12DescriptorHeap,
    stride: usize,
}

impl FCardCaptureAtlas {
    pub(super) const FORMATS: [DXGI_FORMAT; 3] = [
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R11G11B10_FLOAT,
    ];

    /// Create a compact capture atlas with separate albedo, normal and radiance targets.
    pub(super) fn new(device: &ID3D12Device, size: [u32; 2]) -> Result<Self, String> {
        if size.iter().any(|&n| n == 0 || n > 16384) {
            return Err(format!("Invalid capture atlas {size:?}"));
        }
        let depth = shadow_depth::FShadowDepthAtlas::new(device, size)
            .map_err(|e| format!("Create card depth: {e}"))?;
        let [a, n, e] = Self::FORMATS.map(|format| FSceneTextures::image(device, size, format));
        let images = [
            a.map_err(|e| format!("Create card albedo: {e}"))?,
            n.map_err(|e| format!("Create card normal: {e}"))?,
            e.map_err(|e| format!("Create card emissive: {e}"))?,
        ];
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: images.len() as u32,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The descriptor count equals the number of textures and each format supports an RTV.
        let (rtv, stride) = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Create card descriptors: {e}"))?;
            let stride = device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            let mut handle = heap.GetCPUDescriptorHandleForHeapStart();
            for image in &images {
                device.CreateRenderTargetView(image, None, handle);
                handle.ptr += stride;
            }
            (heap, stride)
        };
        Ok(Self {
            size,
            images,
            depth,
            rtv,
            stride,
        })
    }

    /// Clear the transient surfaces once before emitting any page rectangles.
    pub(super) fn begin(&self, list: &ID3D12GraphicsCommandList) {
        let depth = self.depth.depth_handle();
        #[allow(unsafe_code)]
        // SAFETY: The atlas retains three contiguous render targets and a matching writable DSV.
        unsafe {
            let mut handle = self.rtv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(3, Some(&handle), true, Some(&depth));
            list.ClearDepthStencilView(depth, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
            for clear in [[0.; 4], [0.5, 0.5, 0., 0.], [0.; 4]] {
                list.ClearRenderTargetView(handle, &clear, None);
                handle.ptr += self.stride;
            }
        }
    }

    /// Restrict card rasterization to a half-open rectangle, including nonsquare suballocations.
    pub(super) fn viewport(
        &self,
        list: &ID3D12GraphicsCommandList,
        rect: [[u32; 2]; 2],
    ) -> Result<(), String> {
        let [[x, y], [end_x, end_y]] = rect;
        if x >= end_x || y >= end_y || end_x > self.size[0] || end_y > self.size[1] {
            return Err(format!(
                "Invalid capture region {rect:?} for {:?}",
                self.size
            ));
        }
        let viewport = D3D12_VIEWPORT {
            TopLeftX: x as f32,
            TopLeftY: y as f32,
            Width: (end_x - x) as f32,
            Height: (end_y - y) as f32,
            MinDepth: 0.,
            MaxDepth: 1.,
        };
        let scissor = RECT {
            left: x as i32,
            top: y as i32,
            right: end_x as i32,
            bottom: end_y as i32,
        };
        #[allow(unsafe_code)]
        // SAFETY: The validated pixel bounds lie within the dimensions of every bound target.
        unsafe {
            list.RSSetViewports(&[viewport]);
            list.RSSetScissorRects(&[scissor]);
        }
        Ok(())
    }

    /// Capture native page outputs before reusing the temporary atlas.
    pub(super) fn dump(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        for (name, image) in [
            "Lumen.CardCaptureAlbedoAtlas",
            "Lumen.CardCaptureNormalAtlas",
            "Lumen.CardCaptureEmissiveAtlas",
        ]
        .into_iter()
        .zip(&self.images)
        {
            dump.texture(name, image, D3D12_RESOURCE_STATE_RENDER_TARGET)
                .map_err(|e| format!("Read {name}: {e}"))?;
        }
        dump.texture(
            "Lumen.CardCaptureDepthStencilAtlas",
            &self.depth.resource,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        )
        .map_err(|e| format!("Read Lumen card capture depth: {e}"))
    }
}

pub(super) struct FCardCopyPipeline {
    root: ID3D12RootSignature,
    layers: [ID3D12PipelineState; 4],
}

impl FCardCopyPipeline {
    /// Bind destination and source rectangles in VS space and capture layers in PS space.
    fn signature(device: &ID3D12Device) -> Result<ID3D12RootSignature, String> {
        let range = |count| D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: count,
            ..Default::default()
        };
        let rectangles = range(2);
        let textures = range(4);
        let table = |visibility, range: &D3D12_DESCRIPTOR_RANGE| D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            ShaderVisibility: visibility,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: range,
                },
            },
        };
        let params = [
            table(D3D12_SHADER_VISIBILITY_VERTEX, &rectangles),
            table(D3D12_SHADER_VISIBILITY_PIXEL, &textures),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                ShaderVisibility: D3D12_SHADER_VISIBILITY_VERTEX,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        Num32BitValues: 7,
                        ..Default::default()
                    },
                },
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_POINT,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let signature = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let mut serialized = None;
        #[allow(unsafe_code)]
        // SAFETY: Parameter ranges and the sampler outlive serialization and retain stage-specific visibility.
        unsafe {
            D3D12SerializeRootSignature(
                &signature,
                D3D_ROOT_SIGNATURE_VERSION_1,
                &mut serialized,
                None,
            )
        }
        .map_err(|e| format!("Serialize surface copy signature: {e}"))?;
        let blob = serialized.ok_or("Missing surface copy signature")?;
        #[allow(unsafe_code)]
        // SAFETY: The blob owns the entire byte slice until root creation returns.
        unsafe {
            device.CreateRootSignature(
                0,
                std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                ),
            )
        }
        .map_err(|e| format!("Create surface copy signature: {e}"))
    }

    /// Build one native LumenCardCopyPS pipeline for each uncompressed atlas layer.
    pub(super) fn new(device: &ID3D12Device, shaders: &[Vec<u8>; 5]) -> Result<Self, String> {
        let root = Self::signature(device).map_err(|e| format!("Bind surface copy: {e}"))?;
        let create = |layer: usize| {
            FD3D12DynamicRHI::graphics_pipeline(
                device,
                &root,
                &shaders[0],
                &shaders[layer + 1],
                |desc| {
                    desc.RTVFormats[0] = FSurfaceCacheAtlas::FORMATS[layer];
                },
            )
            .map_err(|e| format!("Create surface layer {layer}: {e}"))
        };
        let layers = [create(0)?, create(1)?, create(2)?, create(3)?];
        Ok(Self { root, layers })
    }
}

struct FCardRadiosityDispatch {
    tiles: ID3D12Resource,
    arguments: ID3D12Resource,
    signature: ID3D12CommandSignature,
    layout: rhi::FRHIRadiosityLayout,
}

impl FCardRadiosityDispatch {
    const ARGUMENT_WORDS: u32 = 15;

    /// Create a dispatch-only signature so indirect execution preserves the deferred root bindings.
    fn signature(device: &ID3D12Device) -> Result<ID3D12CommandSignature, String> {
        let argument = D3D12_INDIRECT_ARGUMENT_DESC {
            Type: D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH,
            ..Default::default()
        };
        let desc = D3D12_COMMAND_SIGNATURE_DESC {
            ByteStride: std::mem::size_of::<D3D12_DISPATCH_ARGUMENTS>() as u32,
            NumArgumentDescs: 1,
            pArgumentDescs: &argument,
            NodeMask: 0,
        };
        let mut result = None;
        #[allow(unsafe_code)]
        // SAFETY: The single descriptor lives through creation and contains no root argument.
        unsafe { device.CreateCommandSignature(&desc, None, &mut result) }
            .map_err(|e| format!("Create radiosity dispatch signature: {e}"))?;
        result.ok_or_else(|| "D3D12 returned an empty dispatch signature".into())
    }

    /// Allocate one entry per possible sub-tile and reserve a separate counter word.
    fn new(device: &ID3D12Device, layout: rhi::FRHIRadiosityLayout) -> Result<Self, String> {
        let capacity = layout.tile_capacity;
        let allocate = |words: u32| {
            FD3D12DynamicRHI::commit_buffer(
                device,
                words as usize * 4,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )
            .map_err(|e| format!("Allocate {words} radiosity words: {e}"))
        };
        Ok(Self {
            tiles: allocate(1 + capacity).map_err(|e| format!("Allocate tile queue: {e}"))?,
            arguments: allocate(Self::ARGUMENT_WORDS)
                .map_err(|e| format!("Allocate dispatch records: {e}"))?,
            signature: Self::signature(device)
                .map_err(|e| format!("Initialize indirect dispatch: {e}"))?,
            layout,
        })
    }

    /// Publish typed views for the compacted queue and dispatch records.
    fn bind(
        device: &ID3D12Device,
        dispatch: Option<&Self>,
        mut slot: D3D12_CPU_DESCRIPTOR_HANDLE,
        stride: usize,
    ) {
        for (resource, words) in [
            (
                dispatch.map(|work| &work.tiles),
                dispatch.map_or(1, |work| 1 + work.layout.tile_capacity),
            ),
            (dispatch.map(|work| &work.arguments), Self::ARGUMENT_WORDS),
        ] {
            let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        NumElements: words,
                        ..Default::default()
                    },
                },
            };
            #[allow(unsafe_code)]
            // SAFETY: The final two slots have matching typed buffer descriptors even in an empty scene.
            unsafe {
                device.CreateUnorderedAccessView(resource, None, Some(&view), slot);
            }
            slot.ptr += stride;
        }
    }

    /// Order allocator reset, work compaction and argument generation on the graphics queue.
    fn synchronize(list: &ID3D12GraphicsCommandList) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
            },
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: A null UAV resource orders all allocations used by the previous dispatch.
        unsafe {
            list.ResourceBarrier(&[barrier]);
        }
    }

    /// Validate the upper bound from the page schedule without reading the GPU counter back.
    fn validate(&self, constants: [u32; 8], tiles: u32) -> Result<u32, String> {
        if tiles != constants[5] >> 7 {
            return Err(format!("Mismatched radiosity schedule for {tiles} tiles"));
        }
        self.layout
            .dispatch_capacity(tiles)
            .map_err(|e| format!("Validate queue size: {e}"))
    }

    /// Compact valid texels once per probe and generate all dispatch counts on the device.
    fn prepare(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipelines: &[ID3D12PipelineState; 7],
        constants: [u32; 8],
        tiles: u32,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let work = self
            .validate(constants, tiles)
            .map_err(|e| format!("Validate radiosity dispatch: {e}"))?;
        dump.begin(
            "LumenScene/Radiosity/BuildRadiosityTiles",
            &[
                "Lumen.Radiosity.CardTiles",
                "Lumen.PageBuffer",
                "Lumen.SurfaceCache.Depth",
            ],
        );
        #[allow(unsafe_code)]
        // SAFETY: Eight constants describe a validated immutable tile list and its retained output queue.
        unsafe {
            list.SetComputeRoot32BitConstants(4, 8, constants.as_ptr().cast(), 0);
            list.SetPipelineState(&pipelines[4]);
            list.Dispatch(1, 1, 1);
            Self::synchronize(list);
            list.SetPipelineState(&pipelines[5]);
            list.Dispatch(tiles.div_ceil(64), 1, 1);
            Self::synchronize(list);
        }
        dump.end();
        dump.buffer(
            "Lumen.RadiosityTiles",
            &self.tiles,
            "PF_R32_UINT",
            [work + 1, 1],
        )
        .map_err(|e| format!("Capture radiosity tile allocator: {e}"))?;
        dump.begin(
            "LumenScene/Radiosity/IndirectArgs",
            &["Lumen.RadiosityTiles"],
        );
        #[allow(unsafe_code)]
        // SAFETY: The argument shader writes five non-overlapping dispatch records.
        unsafe {
            list.SetPipelineState(&pipelines[6]);
            list.Dispatch(1, 1, 1);
        }
        dump.end();
        dump.buffer(
            "Lumen.RadiosityIndirectArgs",
            &self.arguments,
            "PF_R32_UINT",
            [3, 5],
        )
        .map_err(|e| format!("Capture radiosity dispatch counts: {e}"))?;
        FD3D12DynamicRHI::transition(
            list,
            &self.arguments,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
        );
        Ok(())
    }

    /// Execute the selected record without waiting for CPU visibility of the tile count.
    fn execute(&self, list: &ID3D12GraphicsCommandList, pipeline: &ID3D12PipelineState, slot: u64) {
        let offset = slot * std::mem::size_of::<D3D12_DISPATCH_ARGUMENTS>() as u64;
        #[allow(unsafe_code)]
        // SAFETY: Each slot addresses one dispatch triple in the indirect argument buffer.
        unsafe {
            list.SetPipelineState(pipeline);
            list.ExecuteIndirect(&self.signature, 1, &self.arguments, offset, None, 0);
        }
    }

    /// Restore writable arguments before the next page update.
    fn finish(&self, list: &ID3D12GraphicsCommandList) {
        FD3D12DynamicRHI::transition(
            list,
            &self.arguments,
            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
    }
}

pub(super) struct FSurfaceCacheAtlas {
    dispatch: FCardRadiosityDispatch,
    pub(super) radiosity: rhi::FRHIRadiosityParameters,
    pub(super) size: [u32; 2],
    images: [ID3D12Resource; 13],
    rtv: ID3D12DescriptorHeap,
    stride: usize,
}

impl FSurfaceCacheAtlas {
    const FORMATS: [DXGI_FORMAT; 4] = [
        DXGI_FORMAT_R16_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8_UNORM,
        DXGI_FORMAT_R11G11B10_FLOAT,
    ];

    const RADIOSITY_FORMATS: [DXGI_FORMAT; 7] = [
        DXGI_FORMAT_R11G11B10_FLOAT,
        DXGI_FORMAT_R8_UNORM,
        DXGI_FORMAT_R11G11B10_FLOAT,
        DXGI_FORMAT_R11G11B10_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
    ];

    /// Respect the device texture dimension limit before allocating any layers.
    fn radiosity_extents(layout: rhi::FRHIRadiosityLayout) -> Result<[[u32; 2]; 7], String> {
        let rhi::FRHIRadiosityLayout {
            physical,
            history,
            rays,
            probes,
            ..
        } = layout;
        if rays.iter().any(|&n| n > 16384) {
            return Err(format!("Radiosity extent exceeds D3D12 limits: {rays:?}"));
        }
        Ok([physical, history, rays, rays, probes, probes, probes])
    }

    /// Allocate persistent card material, lighting, temporal and per-probe targets.
    pub(super) fn new(
        device: &ID3D12Device,
        size: [u32; 2],
        radiosity: rhi::FRHIRadiosityParameters,
    ) -> Result<Self, String> {
        if size.iter().any(|&n| n == 0 || n > 8192) {
            return Err(format!("Invalid physical card atlas {size:?}"));
        }
        let layout = radiosity
            .layout(size)
            .map_err(|e| format!("Compute probe extents: {e}"))?;
        let extents = Self::radiosity_extents(layout)
            .map_err(|e| format!("Create surface cache layout: {e}"))?;
        let layer = |i: usize| {
            FSceneTextures::create_image(
                device,
                extents[i],
                Self::RADIOSITY_FORMATS[i],
                D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                    | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
            .map_err(|e| format!("Allocate radiosity layer {i} at {:?}: {e}", extents[i]))
        };
        let lighting = || {
            FSceneTextures::create_image(
                device,
                size,
                DXGI_FORMAT_R11G11B10_FLOAT,
                D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                    | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
        };
        let [d, a, n, e] = Self::FORMATS.map(|format| FSceneTextures::image(device, size, format));
        let images = [
            d.map_err(|e| format!("Allocate surface depth: {e}"))?,
            a.map_err(|e| format!("Allocate surface albedo: {e}"))?,
            n.map_err(|e| format!("Allocate surface normals: {e}"))?,
            e.map_err(|e| format!("Allocate surface emissive: {e}"))?,
            lighting().map_err(|e| format!("Allocate direct lighting atlas: {e}"))?,
            lighting().map_err(|e| format!("Allocate final lighting atlas: {e}"))?,
            layer(0)?,
            layer(1)?,
            layer(2)?,
            layer(3)?,
            layer(4)?,
            layer(5)?,
            layer(6)?,
        ];
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: images.len() as u32,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The heap contains one matching target descriptor per retained layer.
        let (rtv, stride) = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Create physical card targets: {e}"))?;
            let stride = device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            let mut slot = heap.GetCPUDescriptorHandleForHeapStart();
            for image in &images {
                device.CreateRenderTargetView(image, None, slot);
                slot.ptr += stride;
            }
            (heap, stride)
        };
        let dispatch = FCardRadiosityDispatch::new(device, layout)
            .map_err(|e| format!("Create radiosity work queue: {e}"))?;
        Ok(Self {
            size,
            radiosity,
            images,
            dispatch,
            rtv,
            stride,
        })
    }

    /// Set up one instance of the mounted six-vertex rectangle shader per mapped page.
    pub(super) fn copy(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        source: &FCardCaptureAtlas,
        bindings: &FCardCopyBindings,
        clear: bool,
    ) {
        let [w, h] = self.size;
        let [u, v] = source.size;
        let constants = [
            1.,
            1. / w as f32,
            1. / h as f32,
            0.,
            1. / u as f32,
            1. / v as f32,
            0.,
        ];
        source.transition(list, true);
        #[allow(unsafe_code)]
        // SAFETY: The descriptor table, rectangle buffer and four source textures survive submission.
        unsafe {
            list.SetGraphicsRootSignature(&pipeline.root);
            list.SetDescriptorHeaps(&[Some(bindings.heap.clone())]);
            let mut slot = bindings.heap.GetGPUDescriptorHandleForHeapStart();
            list.SetGraphicsRootDescriptorTable(0, slot);
            slot.ptr += 2 * bindings.stride;
            list.SetGraphicsRootDescriptorTable(1, slot);
            list.SetGraphicsRoot32BitConstants(2, 7, constants.as_ptr().cast(), 0);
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
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            let mut target = self.rtv.GetCPUDescriptorHandleForHeapStart();
            for (layer, state) in pipeline.layers.iter().enumerate() {
                list.OMSetRenderTargets(1, Some(&target), false, None);
                if clear {
                    let value = if layer == 0 {
                        [1., 0., 0., 0.]
                    } else {
                        [0.; 4]
                    };
                    list.ClearRenderTargetView(target, &value, None);
                }
                list.SetPipelineState(state);
                list.DrawInstanced(6, bindings.count, 0, 0);
                target.ptr += self.stride;
            }
            for rects in bindings.lighting_clear.lighting_layers() {
                if clear {
                    list.ClearRenderTargetView(target, &[0.; 4], None);
                } else if !rects.is_empty() {
                    list.ClearRenderTargetView(target, &[0.; 4], Some(rects));
                }
                target.ptr += self.stride;
            }
        }
        source.transition(list, false);
    }

    /// Dispatch packed direct-lighting tiles and restore both atlases for probe lookup.
    pub(super) fn shade_tiles(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &ID3D12PipelineState,
        mut constants: [u32; 8],
        count: u32,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        dump.begin(
            "LumenScene/DirectLighting/LumenCardBatchDirectLighting",
            &[
                "Lumen.CardTiles",
                "Lumen.Cards",
                "Lumen.PageBuffer",
                "Lumen.CardPageUpdateDataBuffer",
                "Lumen.SurfaceCache.Depth",
                "Lumen.SurfaceCache.Albedo",
                "Lumen.SurfaceCache.Normal",
                "Lumen.SurfaceCache.Emissive",
                "Scene",
            ],
        );
        if count != 0 {
            for layer in &self.images[4..6] {
                FD3D12DynamicRHI::transition(list, layer, read, write);
            }
            #[allow(unsafe_code)]
            // SAFETY: Each group writes a distinct resident tile and root constants are copied immediately.
            unsafe {
                list.SetPipelineState(pipeline);
                let mut first = 0;
                while first < count {
                    let groups = (count - first).min(65535);
                    constants[3] = first;
                    list.SetComputeRoot32BitConstants(4, 8, constants.as_ptr().cast(), 0);
                    list.Dispatch(groups, 1, 1);
                    first += groups;
                }
            }
            for layer in &self.images[4..6] {
                FD3D12DynamicRHI::transition(list, layer, write, read);
            }
        }
        dump.end();
        dump.texture("Lumen.SceneDirectLighting", &self.images[4], read)
            .map_err(|e| format!("Dump direct lighting: {e}"))?;
        Ok(())
    }

    /// Transition only the writable layers, preserving shader access to previous bounce lighting.
    fn transition_radiosity(
        &self,
        list: &ID3D12GraphicsCommandList,
        outputs: &[(usize, &str)],
        write: bool,
    ) {
        let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let (from, to) = if write { (srv, uav) } else { (uav, srv) };
        for &(index, _) in outputs {
            FD3D12DynamicRHI::transition(list, &self.images[index], from, to);
        }
    }

    /// Run diffuse interreflection before the radiance cache queries the new outgoing radiance.
    pub(super) fn update_radiosity(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipelines: &[ID3D12PipelineState; 7],
        constants: [u32; 8],
        tiles: u32,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        if tiles > 0 {
            self.dispatch
                .prepare(list, pipelines, constants, tiles, dump)
                .map_err(|e| format!("Build indirect transport work: {e}"))?;
        }
        let stages = [
            (
                "LumenScene/Radiosity/Trace",
                &[
                    "Lumen.RadiosityTiles",
                    "Lumen.RadiosityIndirectArgs",
                    "Lumen.SurfaceCache.Depth",
                    "Lumen.SurfaceCache.Normal",
                    "Lumen.Cards",
                    "Lumen.PageBuffer",
                    "Lumen.CardPageUpdateDataBuffer",
                    "Lumen.SceneDirectLighting",
                    "PreviousEyeAdaptationBuffer",
                ][..],
                &[(8, "Lumen.Radiosity.TraceRadianceAtlas")][..],
                3,
            ),
            (
                "LumenScene/Radiosity/SpatialFilterProbeRadiance",
                &[
                    "Lumen.Radiosity.TraceRadianceAtlas",
                    "Lumen.SurfaceCache.Depth",
                    "Lumen.SurfaceCache.Normal",
                ][..],
                &[(9, "Lumen.Radiosity.FilteredTraceRadianceAtlas")][..],
                0,
            ),
            (
                "LumenScene/Radiosity/ConvertToSH",
                &[
                    "Lumen.Radiosity.FilteredTraceRadianceAtlas",
                    "Lumen.SurfaceCache.Normal",
                ][..],
                &[
                    (10, "Lumen.Radiosity.ProbeSHRedAtlas"),
                    (11, "Lumen.Radiosity.ProbeSHGreenAtlas"),
                    (12, "Lumen.Radiosity.ProbeSHBlueAtlas"),
                ][..],
                2,
            ),
            (
                "LumenScene/Radiosity/Integrate",
                &[
                    "Lumen.Radiosity.ProbeSHRedAtlas",
                    "Lumen.Radiosity.ProbeSHGreenAtlas",
                    "Lumen.Radiosity.ProbeSHBlueAtlas",
                    "Lumen.SceneDirectLighting",
                    "Lumen.SurfaceCache.Albedo",
                    "Lumen.SurfaceCache.Emissive",
                ][..],
                &[
                    (6, "Lumen.SceneIndirectLighting"),
                    (7, "Lumen.Radiosity.NumFramesAccumulatedAtlas"),
                    (5, "Lumen.SceneFinalLighting"),
                ][..],
                4,
            ),
        ];
        for (pipeline, (name, inputs, outputs, slot)) in pipelines.iter().zip(stages) {
            if tiles != 0 {
                dump.begin(name, inputs);
                self.transition_radiosity(list, outputs, true);
                self.dispatch.execute(list, pipeline, slot);
                self.transition_radiosity(list, outputs, false);
                dump.end();
            }
            for &(index, label) in outputs {
                dump.texture(
                    label,
                    &self.images[index],
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                )
                .map_err(|e| format!("Read back {label}: {e}"))?;
            }
        }
        if tiles != 0 {
            self.dispatch.finish(list);
        }
        Ok(())
    }

    /// Snapshot the physical atlas after encoding the new rows of the page table.
    pub(super) fn dump(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        let names = [
            "Lumen.SurfaceCache.Depth",
            "Lumen.SurfaceCache.Albedo",
            "Lumen.SurfaceCache.Normal",
            "Lumen.SurfaceCache.Emissive",
        ];
        for (name, layer) in names.into_iter().zip(&self.images) {
            dump.texture(name, layer, D3D12_RESOURCE_STATE_RENDER_TARGET)
                .map_err(|e| format!("Dump {name}: {e}"))?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct FCardLightingClearRects {
    physical: Vec<RECT>,
    history: Vec<RECT>,
    probes: Vec<RECT>,
    rays: Vec<RECT>,
}

impl FCardLightingClearRects {
    /// Translate a physical page into the exact lattice occupied by one radiosity layer.
    fn project(rect: [[u32; 2]; 2], divisor: u32, multiplier: u32) -> RECT {
        let scale = |v: u32| (v / divisor * multiplier) as i32;
        RECT {
            left: scale(rect[0][0]),
            top: scale(rect[0][1]),
            right: scale(rect[1][0]),
            bottom: scale(rect[1][1]),
        }
    }

    /// Prevent recycled atlas storage from contributing unrelated lighting or probe samples.
    fn new(source: &rhi::FRHICardCapture) -> Result<Self, String> {
        let mut result = Self::default();
        if source.reset {
            return Ok(result);
        }
        let params = source.radiosity;
        let spacing = params.probe_spacing;
        params
            .layout(source.atlas_size)
            .map_err(|e| format!("Invalid lighting clear grid: {e}"))?;
        for page in &source.pages {
            if page.retain_in_place {
                if !page.resample_last_lighting {
                    return Err(format!(
                        "Card {} has no previous lighting to retain",
                        page.card_index
                    ));
                }
                continue;
            }
            let rect = page.destination;
            if rect.as_flattened().iter().any(|n| !n.is_multiple_of(8)) {
                return Err(format!(
                    "Misaligned lighting region for card {}: {rect:?}",
                    page.card_index
                ));
            }
            result.physical.push(Self::project(rect, 1, 1));
            result.history.push(Self::project(rect, 8, 1));
            result.probes.push(Self::project(rect, spacing, 1));
            result
                .rays
                .push(Self::project(rect, spacing, params.hemisphere_resolution));
        }
        Ok(result)
    }

    /// Follow the direct, final, indirect, history, trace, filter and SH target ordering.
    fn lighting_layers(&self) -> [&[RECT]; 9] {
        [
            &self.physical,
            &self.physical,
            &self.physical,
            &self.history,
            &self.rays,
            &self.rays,
            &self.probes,
            &self.probes,
            &self.probes,
        ]
    }
}

pub(super) struct FCardCopyBindings {
    lighting_clear: FCardLightingClearRects,
    _rectangles: ID3D12Resource,
    heap: ID3D12DescriptorHeap,
    stride: u64,
    count: u32,
}

impl FCardCopyBindings {
    /// Serialize destination bounds followed by the corresponding capture rectangle array.
    fn rectangles(source: &rhi::FRHICardCapture) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::with_capacity(source.pages.len() * 32);
        for destination in [true, false] {
            for page in &source.pages {
                let (rect, size) = if destination {
                    (page.destination, source.atlas_size)
                } else {
                    (page.rect, source.size)
                };
                for (axis, limit) in size.into_iter().enumerate() {
                    if rect[1][axis] > limit
                        || rect[0][axis] >= rect[1][axis]
                        || page.destination[1][axis].checked_sub(page.destination[0][axis])
                            != page.rect[1][axis].checked_sub(page.rect[0][axis])
                    {
                        return Err(format!(
                            "Mismatched card copy region {}: {rect:?}",
                            page.page_index
                        ));
                    }
                }
                for v in rect.into_iter().flatten() {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        Ok(bytes)
    }

    /// Upload two typed rectangle arrays and assign consecutive SRVs for the pixel stage.
    pub(super) fn new(
        rhi: &FD3D12DynamicRHI,
        source: &rhi::FRHICardCapture,
        atlas: &FCardCaptureAtlas,
    ) -> Result<Self, String> {
        let count =
            u32::try_from(source.pages.len()).map_err(|e| format!("Count page copies: {e}"))?;
        let bytes =
            Self::rectangles(source).map_err(|e| format!("Encode page copy coordinates: {e}"))?;
        let rectangles = rhi
            .buffer(bytes.len(), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Create card rectangles: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&rectangles, &[(0, &bytes)])
            .map_err(|e| format!("Upload card rectangles: {e}"))?;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 6,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        let device = &rhi.device;
        #[allow(unsafe_code)]
        // SAFETY: Both typed buffer ranges are contained in the upload and all texture slots are populated.
        unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Create card copy SRVs: {e}"))?;
            let stride = device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            let mut slot = heap.GetCPUDescriptorHandleForHeapStart();
            for first in [0, count] {
                let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32G32B32A32_UINT,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            FirstElement: u64::from(first),
                            NumElements: count,
                            ..Default::default()
                        },
                    },
                };
                device.CreateShaderResourceView(&rectangles, Some(&srv), slot);
                slot.ptr += stride;
            }
            for image in &atlas.images {
                device.CreateShaderResourceView(image, None, slot);
                slot.ptr += stride;
            }
            shadow_depth::FShadowDepthAtlas::install(Some(&atlas.depth), device, slot);
            Ok(Self {
                lighting_clear: FCardLightingClearRects::new(source)
                    .map_err(|e| format!("Build page history clears: {e}"))?,
                _rectangles: rectangles,
                heap,
                stride: stride as u64,
                count,
            })
        }
    }
}

impl FCardCaptureAtlas {
    /// Move capture outputs between render and pixel sampling states.
    fn transition(&self, list: &ID3D12GraphicsCommandList, read: bool) {
        let change = |image: &ID3D12Resource, write| {
            let pixel = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
            let (before, after) = if read { (write, pixel) } else { (pixel, write) };
            FD3D12DynamicRHI::transition(list, image, before, after);
        };
        for image in &self.images {
            change(image, D3D12_RESOURCE_STATE_RENDER_TARGET);
        }
        change(&self.depth.resource, D3D12_RESOURCE_STATE_DEPTH_WRITE);
    }
}
