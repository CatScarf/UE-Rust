use super::*;

/// A device-local four-byte texture kept shader-readable between command submissions.
pub struct FD3D12Texture {
    pub(super) resource: ID3D12Resource,
    pub(super) owner: ID3D12Device,
    pub(super) desc: FRHITextureDesc,
    pub(super) copy_format: DXGI_FORMAT,
}

impl FD3D12Texture {
    /// Return the immutable storage descriptor.
    pub fn desc(&self) -> FRHITextureDesc {
        self.desc
    }

    /// Reject cross-device bindings before recording GPU commands.
    pub(super) fn check_owner(&self, device: &ID3D12Device) -> Result<(), String> {
        if self.owner != *device {
            return Err("Texture belongs to another D3D12 device".into());
        }
        Ok(())
    }

    /// Transition only the mip selected by the view.
    pub(super) fn barrier(
        &self,
        list: &ID3D12GraphicsCommandList,
        mip: u16,
        from: D3D12_RESOURCE_STATES,
        to: D3D12_RESOURCE_STATES,
    ) {
        FD3D12DynamicRHI::transition_subresource(list, &self.resource, u32::from(mip), from, to);
    }
}

impl FD3D12DynamicRHI {
    /// Reserve typeless storage for color views and typed storage for UAV operations.
    fn allocate_texture_2d(
        &self,
        desc: FRHITextureDesc,
        format: DXGI_FORMAT,
        slices: u16,
    ) -> Result<FD3D12Texture, String> {
        desc.validate()
            .map_err(|e| format!("Texture allocation: {e}"))?;
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let descriptor = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(desc.extent[0]),
            Height: desc.extent[1],
            DepthOrArraySize: slices,
            MipLevels: desc.num_mips,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: if format != DXGI_FORMAT_R8G8B8A8_UNORM {
                D3D12_RESOURCE_FLAG_NONE
            } else {
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
            },
            ..Default::default()
        };
        let mut resource = None;
        #[allow(unsafe_code)]
        // SAFETY: Validated dimensions and heap descriptors remain live through allocation.
        unsafe {
            self.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &descriptor,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                None,
                &mut resource,
            )
        }
        .map_err(|e| format!("Create texture {desc:?} in {format:?}: {e}"))?;
        Ok(FD3D12Texture {
            owner: self.device.clone(),
            copy_format: if format == DXGI_FORMAT_R8G8B8A8_TYPELESS {
                DXGI_FORMAT_R8G8B8A8_UNORM
            } else {
                format
            },
            desc,
            resource: resource.ok_or("Missing texture resource")?,
        })
    }

    /// Upload six face-major mip chains to a single cube-compatible default heap resource.
    pub(super) fn create_texture_cube(
        &mut self,
        source: &rhi::FRHIMeshTexture,
    ) -> Result<FD3D12Texture, String> {
        let [width, height] = source.extent;
        if width != height || !source.levels.len().is_multiple_of(6) {
            return Err(format!(
                "Invalid cube layout {width}x{height} with {} subresources",
                source.levels.len()
            ));
        }
        let num_mips =
            u16::try_from(source.levels.len() / 6).map_err(|e| format!("Cube mip count: {e}"))?;
        let desc = FRHITextureDesc {
            extent: source.extent,
            num_mips,
        };
        desc.validate()
            .map_err(|e| format!("Cube descriptor: {e}"))?;
        let mut updates = Vec::with_capacity(source.levels.len());
        for (index, data) in source.levels.iter().enumerate() {
            let mip = (index % usize::from(num_mips)) as u16;
            let size = desc
                .mip_extent(mip)
                .map_err(|e| format!("Cube mip {mip}: {e}"))?;
            updates.push(FUpdateTextureRegion2D::packed(mip, size, data));
        }
        let mut image = self
            .allocate_texture_2d(desc, DXGI_FORMAT_R8G8B8A8_UNORM, 6)
            .map_err(|e| format!("Allocate cube: {e}"))?;
        self.upload_texture_subresources(&mut image, &updates, true)
            .map_err(|e| format!("Upload cube: {e}"))?;
        Ok(image)
    }

    /// Initialize every mip in one upload before exposing a texture to shader reads.
    pub fn create_texture_2d(
        &mut self,
        extent: [u32; 2],
        mips: &[&[u8]],
    ) -> Result<FD3D12Texture, String> {
        self.create_sampled_texture(extent, mips, false)
            .map_err(|e| format!("Create typed texture: {e}"))
    }

    /// Upload the immutable, filterable two-channel split-sum BRDF once on this device.
    pub(super) fn prepare_environment_brdf(
        &mut self,
        table: &rhi::FPreintegratedGF,
    ) -> Result<(), String> {
        if self.preintegrated_gf.is_some() {
            return Ok(());
        }
        let extent = rhi::FPreintegratedGF::EXTENT;
        let desc = FRHITextureDesc {
            extent,
            num_mips: 1,
        };
        let mut texture = self
            .allocate_texture_2d(desc, DXGI_FORMAT_R16G16_UNORM, 1)
            .map_err(|e| format!("Allocate PreintegratedGF: {e}"))?;
        let data = FUpdateTextureRegion2D::packed(0, extent, table.texels.as_flattened());
        self.update_texture_2d(&mut texture, &[data])
            .map_err(|e| format!("Upload PreintegratedGF: {e}"))?;
        self.preintegrated_gf = Some(texture);
        Ok(())
    }

    /// Upload linear RGBA8 data for either typed storage or a later sRGB shader view.
    pub(super) fn create_sampled_texture(
        &mut self,
        extent: [u32; 2],
        mips: &[&[u8]],
        typeless: bool,
    ) -> Result<FD3D12Texture, String> {
        let desc = FRHITextureDesc {
            extent,
            num_mips: u16::try_from(mips.len()).map_err(|e| format!("Invalid mip count: {e}"))?,
        };
        desc.validate()
            .map_err(|e| format!("Texture creation: {e}"))?;
        let mut regions = Vec::with_capacity(mips.len());
        for (i, bytes) in mips.iter().enumerate() {
            let size = desc
                .mip_extent(i as u16)
                .map_err(|e| format!("Initial mip {i}: {e}"))?;
            let region = FUpdateTextureRegion2D::packed(i as u16, size, bytes);
            region
                .validate(desc)
                .map_err(|e| format!("Initial data mip {i}: {e}"))?;
            regions.push(region);
        }
        let mut texture = self
            .allocate_texture_2d(
                desc,
                if typeless {
                    DXGI_FORMAT_R8G8B8A8_TYPELESS
                } else {
                    DXGI_FORMAT_R8G8B8A8_UNORM
                },
                1,
            )
            .map_err(|e| format!("Allocate texture chain: {e}"))?;
        self.update_texture_2d(&mut texture, &regions)
            .map_err(|e| format!("Initialize texture: {e}"))?;
        Ok(texture)
    }
}

pub(super) enum Presentation {
    Window(IDXGISwapChain3),
    Offscreen(ID3D12Resource),
}

impl Presentation {
    /// Allocate a BGRA render target with the same format and initial state as the flip chain.
    pub fn offscreen(device: &ID3D12Device, (w, h): (u32, u32)) -> Result<Self, String> {
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
            return Err(format!("Invalid render target {w}x{h}"));
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: w.into(),
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let mut image = None;
        #[allow(unsafe_code)]
        // SAFETY: Both descriptors remain live, and the optional output owns the returned texture.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut image,
            )
        }
        .map_err(|e| format!("Create offscreen texture {w}x{h}: {e}"))?;
        image
            .map(Self::Offscreen)
            .ok_or_else(|| "Null offscreen texture".into())
    }

    /// Resize only after the previous submission fence has completed.
    pub fn resize(&mut self, device: &ID3D12Device, size: (u32, u32)) -> Result<(), String> {
        match self {
            Self::Window(chain) => {
                #[allow(unsafe_code)]
                // SAFETY: No submitted list or outstanding backbuffer reference survives the frame fence.
                unsafe {
                    chain.ResizeBuffers(
                        2,
                        size.0,
                        size.1,
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_SWAP_CHAIN_FLAG(0),
                    )
                }
                .map_err(|e| format!("DXGI resize failed: {e}"))?;
            }
            Self::Offscreen(_) => {
                *self = Self::offscreen(device, size)
                    .map_err(|e| format!("Resize offscreen target: {e}"))?
            }
        }
        Ok(())
    }

    /// Retain a target reference through command submission and optional readback.
    pub fn current(&self) -> Result<ID3D12Resource, String> {
        match self {
            Self::Offscreen(image) => Ok(image.clone()),
            Self::Window(chain) => {
                #[allow(unsafe_code)]
                // SAFETY: The index comes from the same chain, which cannot resize during this call.
                unsafe { chain.GetBuffer(chain.GetCurrentBackBufferIndex()) }
                    .map_err(|e| format!("Acquire DXGI backbuffer: {e}"))
            }
        }
    }
}
