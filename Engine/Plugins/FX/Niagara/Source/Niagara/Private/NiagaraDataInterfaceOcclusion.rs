use std::f32::consts::TAU;

/// Function upgrade version enum matching `FNiagaraOcclusionDIFunctionVersion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FNiagaraOcclusionDIFunctionVersion {
    InitialVersion = 0,
    LWCConversion = 1,
    AddAtmosphereTransmittance = 2,
}

impl FNiagaraOcclusionDIFunctionVersion {
    /// Latest function signature version.
    pub const LATEST: Self = Self::AddAtmosphereTransmittance;
}

/// Shader parameters matching `UNiagaraDataInterfaceOcclusion::FShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNDIOcclusionShaderParameters {
    pub has_cloud_volumetric_texture: bool,
    pub cloud_volumetric_texture_uv_scale: [f32; 2],
    pub cloud_volumetric_texture_uv_max: [f32; 2],
}

impl Default for FNDIOcclusionShaderParameters {
    /// Construct with fallback identity cloud UV bounds `[1, 1]`.
    fn default() -> Self {
        Self {
            has_cloud_volumetric_texture: false,
            cloud_volumetric_texture_uv_scale: [1.0, 1.0],
            cloud_volumetric_texture_uv_max: [1.0, 1.0],
        }
    }
}

/// Result of `QueryOcclusionFactorWithCircle`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FOcclusionCircleResult {
    pub visibility_fraction: f32,
    pub on_screen_fraction: f32,
    pub depth_pass_fraction: f32,
}

/// Result of `QueryCloudOcclusionWithCircle`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FCloudOcclusionCircleResult {
    pub visibility_fraction: f32,
    pub sample_fraction: f32,
    pub atmosphere_transmittance: [f32; 3],
}

impl Default for FCloudOcclusionCircleResult {
    /// Construct unoccluded default transmittance `[1, 1, 1]`.
    fn default() -> Self {
        Self {
            visibility_fraction: 0.0,
            sample_fraction: 0.0,
            atmosphere_transmittance: [1.0, 1.0, 1.0],
        }
    }
}

/// Screen-space depth and cloud occlusion query data interface matching `UNiagaraDataInterfaceOcclusion`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceOcclusion {
    pub cloud_uv_scale: Option<[f32; 2]>,
    pub cloud_uv_max: Option<[f32; 2]>,
}

impl UNiagaraDataInterfaceOcclusion {
    /// Supported GPU HLSL function names (including soft-deprecated aliases) matching `GetFunctionHLSL`.
    pub const GPU_FUNCTIONS: [&'static str; 5] = [
        "QueryOcclusionFactorWithRectangle",
        "QueryOcclusionFactorWithCircle",
        "QueryCloudOcclusionWithCircle",
        "QueryOcclusionFactorWithCircleGPU",
        "QueryOcclusionFactorWithRectangleGPU",
    ];

    /// Return true only for GPU compute simulation targets matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self, is_gpu_compute_sim: bool) -> bool {
        is_gpu_compute_sim
    }

    /// Return true when `function_name` is a supported occlusion GPU function.
    pub fn supports_gpu_function(function_name: &str) -> bool {
        Self::GPU_FUNCTIONS.contains(&function_name)
    }

    /// Upgrade legacy occlusion function calls to `AddAtmosphereTransmittance` matching `UpgradeFunctionCall`.
    pub fn upgrade_function_version(function_name: &str, version: &mut u32) -> bool {
        if *version < FNiagaraOcclusionDIFunctionVersion::LATEST as u32
            && Self::supports_gpu_function(function_name)
        {
            *version = FNiagaraOcclusionDIFunctionVersion::LATEST as u32;
            return true;
        }
        false
    }

    /// Build shader parameters matching `UNiagaraDataInterfaceOcclusion::SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        cloud_resource_bound: bool,
    ) -> FNDIOcclusionShaderParameters {
        if !cloud_resource_bound {
            return FNDIOcclusionShaderParameters::default();
        }
        FNDIOcclusionShaderParameters {
            has_cloud_volumetric_texture: self.cloud_uv_scale.is_some(),
            cloud_volumetric_texture_uv_scale: self.cloud_uv_scale.unwrap_or([1.0, 1.0]),
            cloud_volumetric_texture_uv_max: self.cloud_uv_max.unwrap_or([1.0, 1.0]),
        }
    }

    /// Evaluate rectangular depth occlusion grid in NDC UV space returning `(visibility_fraction, sample_fraction)`.
    pub fn query_occlusion_factor_with_rectangle<F>(
        center_uv: [f32; 2],
        window_uv_size: [f32; 2],
        sample_depth: f32,
        steps_per_line: u32,
        mut sample_scene_depth: F,
    ) -> (f32, f32)
    where
        F: FnMut([f32; 2]) -> f32,
    {
        if steps_per_line == 0 {
            return (0.0, 0.0);
        }
        let total = steps_per_line * steps_per_line;
        let mut on_screen = 0u32;
        let mut passed = 0u32;
        for y in 0..steps_per_line {
            let fy = if steps_per_line == 1 {
                0.0
            } else {
                y as f32 / (steps_per_line - 1) as f32 - 0.5
            };
            for x in 0..steps_per_line {
                let fx = if steps_per_line == 1 {
                    0.0
                } else {
                    x as f32 / (steps_per_line - 1) as f32 - 0.5
                };
                let uv = [
                    center_uv[0] + fx * window_uv_size[0],
                    center_uv[1] + fy * window_uv_size[1],
                ];
                if (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]) {
                    on_screen += 1;
                    if sample_depth <= sample_scene_depth(uv) {
                        passed += 1;
                    }
                }
            }
        }
        let sample_fraction = on_screen as f32 / total as f32;
        let visibility_fraction = if on_screen > 0 {
            passed as f32 / total as f32
        } else {
            0.0
        };
        (visibility_fraction, sample_fraction)
    }

    /// Evaluate concentric circle depth occlusion pattern matching `QueryOcclusionFactorWithCircle`.
    #[allow(clippy::too_many_arguments)]
    pub fn query_occlusion_factor_with_circle<F>(
        center_uv: [f32; 2],
        uv_radius: f32,
        sample_depth: f32,
        include_center_sample: bool,
        num_rings: u32,
        samples_per_ring: u32,
        mut sample_scene_depth: F,
    ) -> FOcclusionCircleResult
    where
        F: FnMut([f32; 2]) -> f32,
    {
        let mut total = 0u32;
        let mut on_screen = 0u32;
        let mut passed = 0u32;
        let mut eval_point = |uv: [f32; 2]| {
            total += 1;
            if (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]) {
                on_screen += 1;
                if sample_depth <= sample_scene_depth(uv) {
                    passed += 1;
                }
            }
        };
        if include_center_sample {
            eval_point(center_uv);
        }
        for ring in 1..=num_rings {
            let r = uv_radius * (ring as f32 / num_rings as f32);
            for s in 0..samples_per_ring {
                let angle = (s as f32 / samples_per_ring.max(1) as f32) * TAU;
                eval_point([
                    center_uv[0] + r * angle.cos(),
                    center_uv[1] + r * angle.sin(),
                ]);
            }
        }
        if total == 0 {
            return FOcclusionCircleResult::default();
        }
        FOcclusionCircleResult {
            visibility_fraction: passed as f32 / total as f32,
            on_screen_fraction: on_screen as f32 / total as f32,
            depth_pass_fraction: if on_screen > 0 {
                passed as f32 / on_screen as f32
            } else {
                0.0
            },
        }
    }

    /// Evaluate volumetric cloud occlusion circle pattern matching `QueryCloudOcclusionWithCircle`.
    #[allow(clippy::too_many_arguments)]
    pub fn query_cloud_occlusion_with_circle<F>(
        center_uv: [f32; 2],
        uv_radius: f32,
        include_center_sample: bool,
        num_rings: u32,
        samples_per_ring: u32,
        mut sample_cloud_transmittance: F,
    ) -> FCloudOcclusionCircleResult
    where
        F: FnMut([f32; 2]) -> (f32, [f32; 3]),
    {
        let mut total = 0u32;
        let mut on_screen = 0u32;
        let mut vis_sum = 0.0f32;
        let mut atm_sum = [0.0f32; 3];
        let mut eval_point = |uv: [f32; 2]| {
            total += 1;
            if (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]) {
                on_screen += 1;
                let (vis, atm) = sample_cloud_transmittance(uv);
                vis_sum += vis;
                atm_sum[0] += atm[0];
                atm_sum[1] += atm[1];
                atm_sum[2] += atm[2];
            }
        };
        if include_center_sample {
            eval_point(center_uv);
        }
        for ring in 1..=num_rings {
            let r = uv_radius * (ring as f32 / num_rings as f32);
            for s in 0..samples_per_ring {
                let angle = (s as f32 / samples_per_ring.max(1) as f32) * TAU;
                eval_point([
                    center_uv[0] + r * angle.cos(),
                    center_uv[1] + r * angle.sin(),
                ]);
            }
        }
        if total == 0 || on_screen == 0 {
            return FCloudOcclusionCircleResult::default();
        }
        let inv_on = 1.0 / on_screen as f32;
        FCloudOcclusionCircleResult {
            visibility_fraction: vis_sum / total as f32,
            sample_fraction: on_screen as f32 / total as f32,
            atmosphere_transmittance: [
                atm_sum[0] * inv_on,
                atm_sum[1] * inv_on,
                atm_sum[2] * inv_on,
            ],
        }
    }
}
