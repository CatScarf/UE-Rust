use super::*;

#[derive(Debug)]
pub struct FD3D12AdapterDesc {
    pub name: String,
    pub ray_tracing_tier: i32,
    pub vendor: u32,
    pub device_id: u32,
    pub dedicated_bytes: usize,
    pub index: u32,
}

impl FD3D12AdapterDesc {
    /// Require both relaxed format casting and the resource creation interface for BC UAVs.
    fn supports_uav_format_aliasing(device: &ID3D12Device) -> Result<bool, String> {
        if device.cast::<ID3D12Device12>().is_err() {
            return Ok(false);
        }
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
        #[allow(unsafe_code)]
        // SAFETY: Options12 has the exact allocation and byte count required by the query.
        unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS12,
                std::ptr::from_mut(&mut options).cast(),
                std::mem::size_of_val(&options) as u32,
            )
        }
        .map_err(|e| format!("Query enhanced barriers and format casting: {e}"))?;
        Ok(options.EnhancedBarriersSupported.as_bool()
            && options.RelaxedFormatCastingSupported.as_bool())
    }

    /// Resolve the requested compression permutation once when creating a capture atlas.
    pub(super) fn surface_cache_compression(
        device: &ID3D12Device,
        requested: rhi::ESurfaceCacheCompression,
    ) -> Result<rhi::ESurfaceCacheCompression, String> {
        if requested == rhi::ESurfaceCacheCompression::Disabled {
            return Ok(requested);
        }
        let bc = Self::supports_bc_texture_compression(device)
            .map_err(|e| format!("Check compressed surface formats: {e}"))?;
        let aliasing = bc
            && requested == rhi::ESurfaceCacheCompression::UAVAliasing
            && Self::supports_uav_format_aliasing(device)
                .map_err(|e| format!("Check aliasable surfaces: {e}"))?;
        Ok(requested.supported(bc, aliasing))
    }

    /// Query typed texture support before enabling the compressed surface cache.
    fn format_support(
        device: &ID3D12Device,
        format: DXGI_FORMAT,
    ) -> Result<D3D12_FEATURE_DATA_FORMAT_SUPPORT, String> {
        let mut query = D3D12_FEATURE_DATA_FORMAT_SUPPORT {
            Format: format,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The feature tag and byte count match the writable format-support query.
        unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_FORMAT_SUPPORT,
                std::ptr::from_mut(&mut query).cast(),
                std::mem::size_of_val(&query) as u32,
            )
        }
        .map_err(|e| format!("Query format support for {format:?}: {e}"))?;
        Ok(query)
    }

    /// Require the full set of sampled BC layers and a writable 128-bit block surface.
    pub(super) fn supports_bc_texture_compression(device: &ID3D12Device) -> Result<bool, String> {
        for format in [
            DXGI_FORMAT_BC7_UNORM,
            DXGI_FORMAT_BC5_UNORM,
            DXGI_FORMAT_BC6H_UF16,
        ] {
            let support = Self::format_support(device, format)
                .map_err(|e| format!("Check surface sampling: {e}"))?;
            let required = D3D12_FORMAT_SUPPORT1_TEXTURE2D
                | D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE
                | D3D12_FORMAT_SUPPORT1_SHADER_LOAD
                | D3D12_FORMAT_SUPPORT1_SHADER_GATHER;
            if !support.Support1.contains(required) {
                return Ok(false);
            }
        }
        let blocks = Self::format_support(device, DXGI_FORMAT_R32G32B32A32_UINT)
            .map_err(|e| format!("Check block output: {e}"))?;
        Ok(blocks.Support1.contains(
            D3D12_FORMAT_SUPPORT1_TEXTURE2D | D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW,
        ) && blocks
            .Support2
            .contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE))
    }

    /// Query explicit wave-size support before requesting a shader model 6.6 kernel.
    pub(super) fn wave_lane_range(device: &ID3D12Device) -> Option<std::ops::RangeInclusive<u32>> {
        let mut model = D3D12_FEATURE_DATA_SHADER_MODEL {
            HighestShaderModel: D3D_SHADER_MODEL_6_6,
        };
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS1::default();
        #[allow(unsafe_code)]
        // SAFETY: Both feature queries use the structure and byte size associated with their feature id.
        let result = unsafe {
            device
                .CheckFeatureSupport(
                    D3D12_FEATURE_SHADER_MODEL,
                    std::ptr::from_mut(&mut model).cast(),
                    std::mem::size_of_val(&model) as u32,
                )
                .and_then(|()| {
                    device.CheckFeatureSupport(
                        D3D12_FEATURE_D3D12_OPTIONS1,
                        std::ptr::from_mut(&mut options).cast(),
                        std::mem::size_of_val(&options) as u32,
                    )
                })
        };
        if let Err(reason) = result {
            tracing::debug!(%reason,"Explicit wave size unavailable for card resampling");
            return None;
        }
        if model.HighestShaderModel.0 < D3D_SHADER_MODEL_6_6.0 || !options.WaveOps.as_bool() {
            return None;
        }
        Some(options.WaveLaneCountMin..=options.WaveLaneCountMax)
    }

    /// Query the inline ray tracing tier without requiring DXR on older drivers.
    pub(super) fn ray_tracing_tier(device: &ID3D12Device) -> i32 {
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        #[allow(unsafe_code)]
        // SAFETY: The output type and length match OPTIONS5.
        let tier = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS5,
                std::ptr::from_mut(&mut options).cast(),
                std::mem::size_of_val(&options) as u32,
            )
        };
        match tier {
            Ok(()) => options.RaytracingTier.0,
            Err(e) => {
                tracing::debug!(reason=%e,"Ray tracing tier unavailable");
                D3D12_RAYTRACING_TIER_NOT_SUPPORTED.0
            }
        }
    }

    /// Walk DXGI's hardware preference order, falling back to ordinary enumeration on older systems.
    pub(super) fn select(factory: &IDXGIFactory4) -> Result<(Self, ID3D12Device), String> {
        let preferred = factory.cast::<IDXGIFactory6>().ok();
        let mut failures = Vec::new();
        for index in 0..u32::MAX {
            #[allow(unsafe_code)]
            // SAFETY: Both factories are live and return a reference-counted adapter for this ordinal.
            let result: windows::core::Result<IDXGIAdapter1> = unsafe {
                match &preferred {
                    Some(dxgi) => {
                        dxgi.EnumAdapterByGpuPreference(index, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)
                    }
                    None => factory.EnumAdapters1(index),
                }
            };
            let adapter = match result {
                Ok(adapter) => adapter,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(format!("Enumerate DXGI adapter {index}: {e}")),
            };
            #[allow(unsafe_code)]
            // SAFETY: The owning adapter remains alive while DXGI fills its descriptor.
            let desc = unsafe { adapter.GetDesc1() }
                .map_err(|e| format!("Describe adapter {index}: {e}"))?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let mut info = Self {
                ray_tracing_tier: D3D12_RAYTRACING_TIER_NOT_SUPPORTED.0,
                name: String::from_utf16_lossy(&desc.Description[..end]),
                vendor: desc.VendorId,
                device_id: desc.DeviceId,
                dedicated_bytes: desc.DedicatedVideoMemory,
                index,
            };
            match Self::open(&adapter) {
                Ok(device) => {
                    info.ray_tracing_tier = Self::ray_tracing_tier(&device);
                    tracing::info!(gpu=%info.name, vendor=info.vendor, device=info.device_id, index,
                        dedicated_mib=info.dedicated_bytes>>20, high_performance=preferred.is_some(), "Selected D3D12 adapter");
                    return Ok((info, device));
                }
                Err(e) => failures.push(format!("{}: {e}", info.name)),
            }
        }
        Err(format!(
            "No hardware D3D12 adapter supports the shader map: {}",
            failures.join(", ")
        ))
    }

    /// Verify shader model support before accepting a graphics device.
    fn open(adapter: &IDXGIAdapter1) -> Result<ID3D12Device, String> {
        if std::env::var_os("UE_D3D12_DEBUG").is_some() {
            let mut debug: Option<ID3D12Debug> = None;
            #[allow(unsafe_code)]
            // SAFETY: Output pointer receives the optional D3D12 debug interface before device creation.
            if unsafe { D3D12GetDebugInterface(&mut debug) }.is_ok()
                && let Some(layer) = debug
            {
                #[allow(unsafe_code)]
                // SAFETY: Valid debug controller interface returned by D3D12GetDebugInterface.
                unsafe {
                    layer.EnableDebugLayer()
                };
            }
        }
        let mut device: Option<ID3D12Device> = None;
        #[allow(unsafe_code)]
        // SAFETY: The adapter and initialized output slot remain valid through device creation.
        unsafe { D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }
            .map_err(|e| format!("Create graphics device: {e}"))?;
        let device = device.ok_or("D3D12 returned a null device")?;
        let mut feature = D3D12_FEATURE_DATA_SHADER_MODEL {
            HighestShaderModel: D3D_SHADER_MODEL_6_0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The feature id, pointer type and byte count describe the same writable structure.
        unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_SHADER_MODEL,
                std::ptr::from_mut(&mut feature).cast(),
                std::mem::size_of_val(&feature) as u32,
            )
        }
        .map_err(|e| format!("Query shader model support: {e}"))?;
        if feature.HighestShaderModel.0 < D3D_SHADER_MODEL_6_0.0 {
            return Err("Shader model 6.0 is required".into());
        }
        Ok(device)
    }
}
