/// HLSL template shader path matching `NDIPlatformSetPrivate::TemplateShaderFile`.
pub const NDI_PLATFORM_SET_TEMPLATE_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfacePlatformSetTemplate.ush";

/// VM and HLSL function name exposed by `UNiagaraDataInterfacePlatformSet`.
pub const NDI_PLATFORM_SET_IS_ACTIVE_FUNC: &str = "IsActive";

/// Shader parameters struct matching `NDIPlatformSetPrivate::FShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNdiPlatformSetShaderParameters {
    pub is_active: i32,
}

/// Render-thread proxy matching `NDIPlatformSetPrivate::FNDIPlatformSetProxy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNdiPlatformSetProxy {
    pub is_active: bool,
}

impl FNdiPlatformSetProxy {
    /// Per-instance render-thread data size is 0 matching `PerInstanceDataPassedToRenderThreadSize`.
    pub fn per_instance_data_passed_to_render_thread_size(&self) -> usize {
        0
    }
}

/// Platform quality mask defining whether a Niagara platform set is active.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraPlatformSetMask {
    pub quality_level_mask: u32,
    pub device_profile_overrides: Vec<(String, bool)>,
}

impl FNiagaraPlatformSetMask {
    /// Evaluate whether the platform set is active for `current_quality_level` and `profile_name`.
    pub fn is_active(&self, current_quality_level: u32, profile_name: &str) -> bool {
        if let Some((_, enabled)) = self
            .device_profile_overrides
            .iter()
            .find(|(name, _)| name == profile_name)
        {
            return *enabled;
        }
        let bit = 1u32.checked_shl(current_quality_level).unwrap_or(0);
        (self.quality_level_mask & bit) != 0
    }
}

/// Niagara data interface exposing platform-set active status to CPU VM and GPU shaders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfacePlatformSet {
    pub platforms: FNiagaraPlatformSetMask,
    pub proxy: FNdiPlatformSetProxy,
}

impl UNiagaraDataInterfacePlatformSet {
    /// Construct a platform-set data interface and sync its proxy.
    pub fn new(platforms: FNiagaraPlatformSetMask, quality_level: u32, profile_name: &str) -> Self {
        let active = platforms.is_active(quality_level, profile_name);
        Self {
            platforms,
            proxy: FNdiPlatformSetProxy { is_active: active },
        }
    }

    /// Sync render-thread proxy state matching `PostLoad` / `RefreshPlatformSet`.
    pub fn refresh_platform_set(&mut self, quality_level: u32, profile_name: &str) {
        self.proxy.is_active = self.platforms.is_active(quality_level, profile_name);
    }

    /// Return whether `function_name` is supported in HLSL (`GetFunctionHLSL`).
    pub fn supports_function_hlsl(&self, function_name: &str) -> bool {
        function_name == NDI_PLATFORM_SET_IS_ACTIVE_FUNC
    }

    /// Populate GPU shader parameters from proxy state matching `SetShaderParameters`.
    pub fn set_shader_parameters(&self) -> FNdiPlatformSetShaderParameters {
        FNdiPlatformSetShaderParameters {
            is_active: i32::from(self.proxy.is_active),
        }
    }

    /// Evaluate `IsActive` across `num_instances` CPU VM instances (`UNiagaraDataInterfacePlatformSet::IsActive`).
    pub fn vm_is_active(
        &self,
        num_instances: usize,
        quality_level: u32,
        profile_name: &str,
        out_bools: &mut Vec<i32>,
    ) {
        let val = if self.platforms.is_active(quality_level, profile_name) {
            -1
        } else {
            0
        };
        out_bools.resize(num_instances, val);
        out_bools.fill(val);
    }

    /// Copy platform set settings matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.platforms = self.platforms.clone();
        destination.proxy = self.proxy;
        true
    }
}
