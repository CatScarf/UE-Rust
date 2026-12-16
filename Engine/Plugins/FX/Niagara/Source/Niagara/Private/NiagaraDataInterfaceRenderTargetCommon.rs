use crate::niagara_data_interface_render_target2d::ENiagaraRt2DFormat;

/// Global render target CVar settings matching `NiagaraDataInterfaceRenderTargetCommon`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraRenderTargetCommonConfig {
    pub ignore_cooked_out: bool,
    pub resolution_multiplier: f32,
    pub override_format_enabled: bool,
    pub override_format: ENiagaraRt2DFormat,
    pub default_settings_format: ENiagaraRt2DFormat,
}

impl Default for FNiagaraRenderTargetCommonConfig {
    /// Construct UE defaults (`GIgnoreCookedOut = true`, `GResolutionMultiplier = 1.0`).
    fn default() -> Self {
        Self {
            ignore_cooked_out: true,
            resolution_multiplier: 1.0,
            override_format_enabled: false,
            override_format: ENiagaraRt2DFormat::RGBA32f,
            default_settings_format: ENiagaraRt2DFormat::RGBA16f,
        }
    }
}

impl FNiagaraRenderTargetCommonConfig {
    /// Resolve a render target format with UAV typed-store fallback chain (`GetRenderTargetFormat`).
    pub fn get_render_target_format<F>(
        &self,
        override_format: bool,
        requested_override: ENiagaraRt2DFormat,
        mut supports_typed_uav_store: F,
    ) -> Option<ENiagaraRt2DFormat>
    where
        F: FnMut(ENiagaraRt2DFormat) -> bool,
    {
        let mut fmt = if override_format {
            requested_override
        } else {
            self.default_settings_format
        };
        if self.override_format_enabled {
            fmt = self.override_format;
        }
        while !supports_typed_uav_store(fmt) {
            let next = remap_format_for_uav_store(fmt);
            if next == fmt {
                return None;
            }
            fmt = next;
        }
        Some(fmt)
    }
}

/// Format upgrade step table matching `FormatRemapTable` in `NiagaraDataInterfaceRenderTargetCommon.cpp`.
pub fn remap_format_for_uav_store(fmt: ENiagaraRt2DFormat) -> ENiagaraRt2DFormat {
    match fmt {
        ENiagaraRt2DFormat::R8 => ENiagaraRt2DFormat::R16f,
        ENiagaraRt2DFormat::RG8 => ENiagaraRt2DFormat::RG16f,
        ENiagaraRt2DFormat::RGBA8 | ENiagaraRt2DFormat::RGBA8Srgb => ENiagaraRt2DFormat::RGBA16f,
        ENiagaraRt2DFormat::R16f => ENiagaraRt2DFormat::R32f,
        ENiagaraRt2DFormat::RG16f => ENiagaraRt2DFormat::RG32f,
        ENiagaraRt2DFormat::RGBA16f => ENiagaraRt2DFormat::RGBA32f,
        ENiagaraRt2DFormat::R32f | ENiagaraRt2DFormat::RG32f | ENiagaraRt2DFormat::RGBA32f => {
            ENiagaraRt2DFormat::RGBA32f
        }
    }
}

/// Map UE `EPixelFormat` name to `ENiagaraRt2DFormat` (`GetRenderTargetFormatFromPixelFormat`).
pub fn get_render_target_format_from_pixel_format(pixel_format: &str) -> ENiagaraRt2DFormat {
    match pixel_format {
        "PF_G8" => ENiagaraRt2DFormat::R8,
        "PF_R8G8" => ENiagaraRt2DFormat::RG8,
        "PF_B8G8R8A8" => ENiagaraRt2DFormat::RGBA8,
        "PF_R16F" => ENiagaraRt2DFormat::R16f,
        "PF_G16R16F" => ENiagaraRt2DFormat::RG16f,
        "PF_R32_FLOAT" => ENiagaraRt2DFormat::R32f,
        "PF_G32R32F" => ENiagaraRt2DFormat::RG32f,
        "PF_A32B32G32R32F" => ENiagaraRt2DFormat::RGBA32f,
        "PF_FloatRGBA" => ENiagaraRt2DFormat::RGBA16f,
        _ => ENiagaraRt2DFormat::RGBA8,
    }
}
