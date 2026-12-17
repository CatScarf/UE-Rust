#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EReflectionMethod {
    None,
    #[default]
    Lumen,
    ScreenSpace,
}

impl EReflectionMethod {
    /// Resolve either the project integer or the enum name stored in a package.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.rsplit("::").next() {
            Some("0" | "None") => Ok(Self::None),
            Some("1" | "Lumen") => Ok(Self::Lumen),
            Some("2" | "ScreenSpace") => Ok(Self::ScreenSpace),
            _ => Err(format!("Unknown reflection method {value}")),
        }
    }
}

/// Select how auto exposure determines target scene luminance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAutoExposureMethod {
    #[default]
    Histogram,
    Basic,
    Manual,
}

impl EAutoExposureMethod {
    /// Resolve either the project integer or the enum name stored in a package.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.rsplit("::").next() {
            Some("0" | "AEM_Histogram") => Ok(Self::Histogram),
            Some("1" | "AEM_Basic") => Ok(Self::Basic),
            Some("2" | "AEM_Manual") => Ok(Self::Manual),
            _ => Err(format!("Unknown exposure method {value}")),
        }
    }
}

/// Read Lumen console variables with the engine's section priority and typed defaults.
struct FReflectionConfig<'a>(&'a ue_core::config::FConfigFile);

impl FReflectionConfig<'_> {
    /// Locate the final assignment within the highest-priority configuration section.
    fn lookup(&self, key: &str) -> Option<&str> {
        for section in [
            "ConsoleVariables",
            "SystemSettings",
            "/Script/Engine.RendererSettings",
        ] {
            if let Some(value) = self.0.values(section, key).last() {
                return Some(value.trim());
            }
        }
        None
    }
    /// Resolve a reflection option without crossing into another rendering subsystem.
    fn value(&self, name: &str) -> Option<&str> {
        self.lookup(&format!("r.Lumen.Reflections.{name}"))
    }

    /// Parse signed integer controls before applying their individual render bounds.
    fn integer(&self, name: &str, default: i32) -> Result<i32, String> {
        let Some(value) = self.value(name) else {
            return Ok(default);
        };
        match value.to_ascii_lowercase().as_str() {
            "true" => Ok(1),
            "false" => Ok(0),
            _ => value
                .parse()
                .map_err(|e| format!("Invalid r.Lumen.Reflections.{name}={value}: {e}")),
        }
    }

    /// Reject non-finite inputs before constructing shader constants.
    fn scalar(&self, name: &str, default: f32) -> Result<f32, String> {
        self.scalar_key(&format!("r.Lumen.Reflections.{name}"), default)
            .map_err(|e| format!("Read reflection scalar {name}: {e}"))
    }

    /// Read shared traversal controls from their original fully qualified names.
    fn scalar_key(&self, name: &str, default: f32) -> Result<f32, String> {
        let Some(value) = self.lookup(name) else {
            return Ok(default);
        };
        let number = value
            .parse::<f32>()
            .map_err(|e| format!("Invalid {name}={value}: {e}"))?;
        if !number.is_finite() {
            return Err(format!("Non-finite {name}={value}"));
        }
        Ok(number)
    }
}

/// Preserve project-wide reflection controls when cameras override post-process volume values.
#[derive(Clone, Copy, Debug)]
pub struct FLumenReflectionSettings {
    pub downsample_factor: i32,
    pub checkerboard: bool,
    pub screen_traces: bool,
    pub distant_screen_traces: i32,
    pub distant_depth_threshold: f32,
    pub distant_max_trace_distance: f32,
    pub distant_step_offset_bias: f32,
    pub screen_iterations: u32,
    pub screen_minimum_occupancy: u32,
    pub relative_depth_thickness: f32,
    pub history_depth_thickness: f32,
    pub sample_scene_color: i32,
    pub hardware_ray_bias: f32,
    pub hardware_normal_bias: f32,
    pub hardware_pullback: f32,
    pub high_res_surface: bool,
    pub surface_cache_feedback: bool,
    pub sample_scene_depth: f32,
    pub sample_scene_normal: f32,
    pub roughness_override: f32,
    pub roughness_clamp: f32,
    pub foliage_roughness: f32,
    pub fade_length: f32,
    pub sampling_bias: f32,
    pub max_ray_intensity: f32,
    pub max_ray_directions: i32,
    pub contrast: f32,
    pub specular_scale: f32,
    pub temporal: bool,
    pub max_frames: f32,
    pub neighborhood_clamp_scale: f32,
    pub history_distance_threshold: f32,
    pub smooth_bias: f32,
    pub reconstruction: bool,
    pub reconstruction_samples: u32,
    pub reconstruction_radius: f32,
    pub reconstruction_roughness_scale: f32,
    pub reconstruction_min_weight: f32,
    pub tonemap_range: f32,
    pub bilateral: bool,
    pub kernel_radius: f32,
    pub num_samples: u32,
    pub depth_weight_scale: f32,
    pub max_disocclusion_frames: i32,
}

impl Default for FLumenReflectionSettings {
    /// Set the opaque reflection defaults independently of camera quality overrides.
    fn default() -> Self {
        Self {
            downsample_factor: 1,
            checkerboard: false,
            screen_traces: true,
            distant_screen_traces: 1,
            distant_depth_threshold: 2.,
            distant_max_trace_distance: 200000.,
            distant_step_offset_bias: 0.,
            screen_iterations: 50,
            screen_minimum_occupancy: 0,
            relative_depth_thickness: 0.005,
            history_depth_thickness: 0.005,
            sample_scene_color: 1,
            hardware_ray_bias: 0.1,
            hardware_normal_bias: 0.1,
            hardware_pullback: 8.,
            high_res_surface: true,
            surface_cache_feedback: true,
            sample_scene_depth: 0.01,
            sample_scene_normal: 85.,
            roughness_override: -1.,
            roughness_clamp: 1.,
            foliage_roughness: 0.2,
            fade_length: 0.1,
            sampling_bias: 0.1,
            max_ray_intensity: 40.,
            max_ray_directions: 1024,
            contrast: 1.,
            specular_scale: 1.,
            temporal: true,
            max_frames: 12.,
            neighborhood_clamp_scale: 1.,
            history_distance_threshold: 0.03,
            smooth_bias: 0.,
            reconstruction: true,
            reconstruction_samples: 5,
            reconstruction_radius: 8.,
            reconstruction_roughness_scale: 1.,
            reconstruction_min_weight: 0.,
            tonemap_range: 10.,
            bilateral: true,
            kernel_radius: 8.,
            num_samples: 4,
            depth_weight_scale: 10000.,
            max_disocclusion_frames: 2,
        }
    }
}

impl FLumenReflectionSettings {
    /// Apply the same trace and reconstruction limits before deriving the dispatch grid.
    fn from_config(file: &ue_core::config::FConfigFile) -> Result<Self, String> {
        let config = FReflectionConfig(file);
        let mut out = Self::default();
        out.read_tracing(&config)
            .map_err(|e| format!("Read reflection tracing: {e}"))?;
        out.read_denoiser(&config)
            .map_err(|e| format!("Read reflection denoiser: {e}"))?;
        Ok(out)
    }

    /// Load ray generation, screen rejection and hardware scene-color policies.
    fn read_tracing(&mut self, c: &FReflectionConfig<'_>) -> Result<(), String> {
        self.downsample_factor = c.integer("DownsampleFactor", self.downsample_factor)?;
        self.checkerboard = c.integer("DownsampleCheckerboard", self.checkerboard.into())? != 0;
        self.screen_traces = c.integer("ScreenTraces", self.screen_traces.into())? != 0;
        self.distant_screen_traces =
            c.integer("DistantScreenTraces", self.distant_screen_traces)?;
        self.distant_depth_threshold = c.scalar(
            "DistantScreenTraces.DepthThreshold",
            self.distant_depth_threshold,
        )?;
        self.distant_max_trace_distance = c.scalar(
            "DistantScreenTraces.MaxTraceDistance",
            self.distant_max_trace_distance,
        )?;
        self.distant_step_offset_bias = c.scalar(
            "DistantScreenTraces.StepOffsetBias",
            self.distant_step_offset_bias,
        )?;
        self.screen_minimum_occupancy = c
            .integer(
                "HierarchicalScreenTraces.MinimumOccupancy",
                self.screen_minimum_occupancy as i32,
            )?
            .max(0) as u32;
        self.screen_iterations = c
            .integer(
                "HierarchicalScreenTraces.MaxIterations",
                self.screen_iterations as i32,
            )?
            .clamp(0, 255) as u32;
        self.relative_depth_thickness = c.scalar(
            "HierarchicalScreenTraces.RelativeDepthThickness",
            self.relative_depth_thickness,
        )?;
        self.history_depth_thickness = c.scalar(
            "HierarchicalScreenTraces.HistoryDepthTestRelativeThickness",
            self.history_depth_thickness,
        )?;
        self.sample_scene_color = c.integer("SampleSceneColorAtHit", self.sample_scene_color)?;
        self.hardware_ray_bias = c.scalar("HardwareRayTracing.Bias", self.hardware_ray_bias)?;
        self.hardware_normal_bias =
            c.scalar("HardwareRayTracing.NormalBias", self.hardware_normal_bias)?;
        self.hardware_pullback = c
            .scalar_key(
                "r.Lumen.HardwareRayTracing.PullbackBias",
                self.hardware_pullback,
            )
            .map_err(|e| format!("Read ray continuation pullback: {e}"))?;
        self.high_res_surface = c.integer("HiResSurface", self.high_res_surface.into())? != 0;
        self.surface_cache_feedback =
            c.integer("SurfaceCacheFeedback", self.surface_cache_feedback.into())? != 0;
        self.sample_scene_depth = c.scalar(
            "SampleSceneColorRelativeDepthThickness",
            self.sample_scene_depth,
        )?;
        self.sample_scene_normal =
            c.scalar("SampleSceneColorNormalTreshold", self.sample_scene_normal)?;
        self.roughness_override = c.scalar("MaxRoughnessToTrace", self.roughness_override)?;
        self.roughness_clamp = c.scalar("MaxRoughnessToTraceClamp", self.roughness_clamp)?;
        self.foliage_roughness =
            c.scalar("MaxRoughnessToTraceForFoliage", self.foliage_roughness)?;
        self.fade_length = c.scalar("RoughnessFadeLength", self.fade_length)?;
        self.sampling_bias = c.scalar("GGXSamplingBias", self.sampling_bias)?;
        self.max_ray_intensity = c.scalar("MaxRayIntensity", self.max_ray_intensity)?;
        self.max_ray_directions =
            c.integer("Temporal.MaxRayDirections", self.max_ray_directions)?;
        self.contrast = c.scalar("Contrast", self.contrast)?;
        self.specular_scale = c.scalar("SpecularScale", self.specular_scale)?;
        self.smooth_bias = c.scalar("SmoothBias", self.smooth_bias)?;
        Ok(())
    }

    /// Load the reconstruction and both denoiser stages as a single view policy.
    fn read_denoiser(&mut self, c: &FReflectionConfig<'_>) -> Result<(), String> {
        self.temporal = c.integer("Temporal", self.temporal.into())? != 0;
        self.max_frames = c.scalar("Temporal.MaxFramesAccumulated", self.max_frames)?;
        self.neighborhood_clamp_scale = c.scalar(
            "Temporal.NeighborhoodClampScale",
            self.neighborhood_clamp_scale,
        )?;
        self.history_distance_threshold = c.scalar(
            "Temporal.DistanceThreshold",
            self.history_distance_threshold,
        )?;
        self.tonemap_range = c.scalar("DenoiserTonemapRange", self.tonemap_range)?;
        self.reconstruction =
            c.integer("ScreenSpaceReconstruction", self.reconstruction.into())? != 0;
        self.reconstruction_samples = c
            .integer(
                "ScreenSpaceReconstruction.NumSamples",
                self.reconstruction_samples as i32,
            )?
            .clamp(0, 64) as u32;
        self.reconstruction_radius = c.scalar(
            "ScreenSpaceReconstruction.KernelRadius",
            self.reconstruction_radius,
        )?;
        self.reconstruction_roughness_scale = c.scalar(
            "ScreenSpaceReconstruction.RoughnessScale",
            self.reconstruction_roughness_scale,
        )?;
        self.reconstruction_min_weight = c.scalar(
            "ScreenSpaceReconstruction.MinWeight",
            self.reconstruction_min_weight,
        )?;
        self.bilateral = c.integer("BilateralFilter", self.bilateral.into())? != 0;
        self.kernel_radius = c.scalar("BilateralFilter.KernelRadius", self.kernel_radius)?;
        self.num_samples = c
            .integer("BilateralFilter.NumSamples", self.num_samples as i32)?
            .clamp(0, 1024) as u32;
        self.depth_weight_scale =
            c.scalar("BilateralFilter.DepthWeightScale", self.depth_weight_scale)?;
        self.max_disocclusion_frames = c.integer(
            "BilateralFilter.MaxDisocclusionFrames",
            self.max_disocclusion_frames,
        )?;
        Ok(())
    }

    /// Combine view quality with the configured horizontal and vertical sampling policy.
    pub fn trace_factor(&self, quality: f32) -> [u32; 2] {
        let factor = if quality <= 0.25 { 2 } else { 1 };
        let x = self.downsample_factor.saturating_mul(factor).clamp(1, 2) as u32;
        [x, if self.checkerboard { 1 } else { x }]
    }

    /// Resolve the post-process roughness cap before the explicit console override.
    pub fn max_roughness(&self, post_process: f32) -> f32 {
        if self.roughness_override >= 0. {
            self.roughness_override
        } else {
            post_process.min(self.roughness_clamp)
        }
    }

    /// Scale the native reconstruction sample count with the final view quality.
    pub fn sample_count(&self, quality: f32) -> u32 {
        if !self.reconstruction {
            return 0;
        }
        let base = self.reconstruction_samples;
        ((quality * base as f32 + 0.5).floor() as u32).clamp(base, 64)
    }
}

/// Immutable RGBA8 post-process texture source keyed by content hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FPostProcessTexture2D {
    pub digest: u64,
    pub extent: [u32; 2],
    pub srgb: bool,
    pub rgba: std::sync::Arc<[u8]>,
}

/// Immutable R16G16B16A16F cubemap mip chain keyed by content hash for ambient IBL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FPostProcessTextureCube {
    pub digest: u64,
    pub size: u32,
    pub mips: std::sync::Arc<[Vec<u8>]>,
}

/// Blended ambient cubemap contributor stored after volume evaluation.
#[derive(Clone, Debug, PartialEq)]
pub struct FAmbientCubemapEntry {
    pub color: [f32; 3],
    pub texture: FPostProcessTextureCube,
}

/// Weighted post-process material pass queued after tone/color setup or before tonemapping.
#[derive(Clone)]
pub struct FWeightedBlendable {
    pub weight: f32,
    pub program: std::sync::Arc<crate::material_compiler::FMaterialProgram>,
}

impl std::fmt::Debug for FWeightedBlendable {
    /// Summarize blendable weight and instruction count for diagnostic formatting.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FWeightedBlendable")
            .field("weight", &self.weight)
            .field("instructions", &self.program.instructions.len())
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct FPostProcessSettings {
    pub lumen_gi: bool,
    pub lumen_reflections: FLumenReflectionSettings,
    pub lumen_hardware_ray_tracing: bool,
    pub lumen_final_gather_quality: f32,
    pub lumen_final_gather_lighting_update_speed: f32,
    pub lumen_ambient_occlusion_intensity: f32,
    pub lumen_scene_detail: f32,
    pub lumen_scene_view_distance: f32,
    pub lumen_diffuse_color_boost: f32,
    pub lumen_scene_lighting_quality: f32,
    pub lumen_scene_lighting_update_speed: f32,
    pub lumen_max_trace_distance: f32,
    pub lumen_skylight_leaking: f32,
    pub lumen_skylight_leaking_tint: [f32; 4],
    pub lumen_full_skylight_leaking_distance: f32,
    pub lumen_reflection_quality: f32,
    pub reflection_method: EReflectionMethod,
    pub lumen_final_gather_screen_traces: bool,
    pub lumen_reflections_screen_traces: bool,
    pub lumen_max_roughness_to_trace_reflections: f32,
    pub screen_space_reflection_intensity: f32,
    pub screen_space_reflection_max_roughness: f32,
    pub screen_space_reflection_quality: f32,
    pub is_temperature_white_balance: bool,
    pub white_temp: f32,
    pub white_tint: f32,
    pub scene_color_tint: [f32; 3],
    pub color_grading_intensity: f32,
    pub color_grading_lut: Option<FPostProcessTexture2D>,
    pub scene_fringe_intensity: f32,
    pub chromatic_aberration_start_offset: f32,
    pub expand_gamut: f32,
    pub blue_correction: f32,
    pub tone_curve_amount: f32,
    pub color_grading: [[f32; 4]; 20],
    pub color_correction_shadows_max: f32,
    pub color_correction_highlights_min: f32,
    pub color_correction_highlights_max: f32,
    pub bloom_intensity: f32,
    pub bloom_gaussian_intensity: f32,
    pub bloom_threshold: f32,
    pub bloom_size_scale: f32,
    pub bloom_sizes: [f32; 6],
    pub bloom_tints: [[f32; 3]; 6],
    pub bloom_dirt_mask: Option<FPostProcessTexture2D>,
    pub bloom_dirt_mask_intensity: f32,
    pub bloom_dirt_mask_tint: [f32; 3],
    pub vignette_intensity: f32,
    pub film_slope: f32,
    pub film_toe: f32,
    pub film_shoulder: f32,
    pub film_black_clip: f32,
    pub film_white_clip: f32,
    pub auto_exposure_bias: f32,
    pub auto_exposure_bias_curve: Option<crate::post_process_volume::FExposureCompensationCurve>,
    pub auto_exposure_method: EAutoExposureMethod,
    pub auto_exposure_apply_physical_camera_exposure: bool,
    pub camera_shutter_speed: f32,
    pub camera_iso: f32,
    pub depth_of_field_fstop: f32,
    pub extended_luminance_range: bool,
    pub auto_exposure_low_percent: f32,
    pub auto_exposure_high_percent: f32,
    pub auto_exposure_min_brightness: f32,
    pub auto_exposure_max_brightness: f32,
    pub auto_exposure_speed_up: f32,
    pub auto_exposure_speed_down: f32,
    pub histogram_log_min: f32,
    pub histogram_log_max: f32,
    pub ambient_cubemap: Option<FPostProcessTextureCube>,
    pub ambient_cubemap_intensity: f32,
    pub ambient_cubemap_tint: [f32; 3],
    pub contributing_cubemaps: Vec<FAmbientCubemapEntry>,
    pub lens_flare_intensity: f32,
    pub lens_flare_tint: [f32; 3],
    pub lens_flare_tints: [[f32; 4]; 8],
    pub lens_flare_bokeh_size: f32,
    pub lens_flare_threshold: f32,
    pub lens_flare_bokeh_shape: Option<FPostProcessTexture2D>,
    pub motion_blur_amount: f32,
    pub motion_blur_max: f32,
    pub motion_blur_target_fps: i32,
    pub motion_blur_per_object_size: f32,
    pub weighted_blendables: Vec<FWeightedBlendable>,
}

impl Default for FPostProcessSettings {
    /// Initialize the film response and exposure compensation for a new view.
    fn default() -> Self {
        Self {
            lumen_gi: false,
            lumen_reflections: Default::default(),
            lumen_hardware_ray_tracing: false,
            lumen_final_gather_quality: 1.,
            lumen_final_gather_lighting_update_speed: 1.,
            lumen_ambient_occlusion_intensity: 1.,
            lumen_scene_detail: 1.,
            lumen_scene_view_distance: 20000.,
            lumen_diffuse_color_boost: 1.,
            lumen_scene_lighting_quality: 1.,
            lumen_scene_lighting_update_speed: 1.,
            lumen_max_trace_distance: 20000.,
            lumen_skylight_leaking: 0.,
            lumen_skylight_leaking_tint: [1.; 4],
            lumen_full_skylight_leaking_distance: 1000.,
            lumen_reflection_quality: 1.,
            reflection_method: EReflectionMethod::default(),
            lumen_final_gather_screen_traces: true,
            lumen_reflections_screen_traces: true,
            lumen_max_roughness_to_trace_reflections: 0.4,
            screen_space_reflection_intensity: 100.,
            screen_space_reflection_max_roughness: 0.6,
            screen_space_reflection_quality: 50.,
            is_temperature_white_balance: true,
            white_temp: 6500.,
            white_tint: 0.,
            scene_color_tint: [1.; 3],
            color_grading_intensity: 1.,
            color_grading_lut: None,
            scene_fringe_intensity: 0.,
            chromatic_aberration_start_offset: 0.,
            expand_gamut: 1.,
            blue_correction: 0.6,
            tone_curve_amount: 1.,
            color_grading: std::array::from_fn(|i| if i % 5 == 4 { [0.; 4] } else { [1.; 4] }),
            color_correction_shadows_max: 0.09,
            color_correction_highlights_min: 0.5,
            color_correction_highlights_max: 1.,
            bloom_intensity: 0.675,
            bloom_gaussian_intensity: 1.,
            bloom_threshold: -1.,
            bloom_size_scale: 4.,
            bloom_sizes: [0.3, 1., 2., 10., 30., 64.],
            bloom_tints: [0.3465, 0.138, 0.1176, 0.066, 0.066, 0.061].map(|x| [x; 3]),
            bloom_dirt_mask: None,
            bloom_dirt_mask_intensity: 0.,
            bloom_dirt_mask_tint: [0.5; 3],
            vignette_intensity: 0.4,
            film_slope: 0.88,
            film_toe: 0.55,
            film_shoulder: 0.26,
            film_black_clip: 0.,
            film_white_clip: 0.04,
            auto_exposure_bias: 1.,
            auto_exposure_bias_curve: None,
            auto_exposure_method: EAutoExposureMethod::Histogram,
            auto_exposure_apply_physical_camera_exposure: true,
            camera_shutter_speed: 60.,
            camera_iso: 100.,
            depth_of_field_fstop: 4.,
            extended_luminance_range: false,
            auto_exposure_low_percent: 10.,
            auto_exposure_high_percent: 90.,
            auto_exposure_min_brightness: 0.03,
            auto_exposure_max_brightness: 8.,
            auto_exposure_speed_up: 3.,
            auto_exposure_speed_down: 1.,
            histogram_log_min: -8.,
            histogram_log_max: 4.,
            ambient_cubemap: None,
            ambient_cubemap_intensity: 1.,
            ambient_cubemap_tint: [1.; 3],
            contributing_cubemaps: Vec::new(),
            lens_flare_intensity: 1.,
            lens_flare_tint: [1.; 3],
            lens_flare_tints: [
                [1., 0.8, 0.4, 0.6],
                [1., 1., 0.6, 0.53],
                [0.8, 0.8, 1., 0.46],
                [0.5, 1., 0.4, 0.39],
                [0.5, 0.8, 1., 0.31],
                [0.9, 1., 0.8, 0.27],
                [1., 0.8, 0.4, 0.22],
                [0.9, 0.7, 0.7, 0.15],
            ],
            lens_flare_bokeh_size: 3.,
            lens_flare_threshold: 8.,
            lens_flare_bokeh_shape: None,
            motion_blur_amount: 0.5,
            motion_blur_max: 5.,
            motion_blur_target_fps: 30,
            motion_blur_per_object_size: 0.,
            weighted_blendables: Vec::new(),
        }
    }
}

impl FPostProcessSettings {
    /// Blend an ambient cubemap entry using FFinalPostProcessSettings::UpdateEntry attenuation rules.
    pub fn update_ambient_cubemap_entry(
        &mut self,
        texture: FPostProcessTextureCube,
        color: [f32; 3],
        weight: f32,
    ) {
        let mut existing = false;
        let weight = weight.clamp(0., 1.);
        for entry in &mut self.contributing_cubemaps {
            if entry.texture.digest == texture.digest {
                for (dst, &src) in entry.color.iter_mut().zip(&color) {
                    *dst += (src - *dst) * weight;
                }
                existing = true;
            } else {
                for dst in &mut entry.color {
                    *dst *= 1. - weight;
                }
            }
        }
        self.contributing_cubemaps
            .retain(|e| e.color.into_iter().any(|c| c.abs() >= 1e-6));
        if !existing {
            let scaled = color.map(|c| c * weight);
            if scaled.into_iter().any(|c| c.abs() >= 1e-6) {
                self.contributing_cubemaps.push(FAmbientCubemapEntry {
                    color: scaled,
                    texture,
                });
            }
        }
    }

    /// Read the project exposure compensation from renderer settings.
    pub fn from_config(config: &ue_core::config::FConfigFile) -> Result<Self, String> {
        let mut settings = Self {
            lumen_reflections: FLumenReflectionSettings::from_config(config)
                .map_err(|e| format!("Configure Lumen reflections: {e}"))?,
            ..Self::default()
        };
        let renderer = "/Script/Engine.RendererSettings";
        let flag = |key: &str, default: bool| -> Result<bool, String> {
            match config
                .values(renderer, key)
                .last()
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("true" | "1") => Ok(true),
                Some("false" | "0") => Ok(false),
                None => Ok(default),
                Some(value) => Err(format!("Unknown {key} flag {value}")),
            }
        };
        settings.extended_luminance_range = flag(
            "r.DefaultFeature.AutoExposure.ExtendDefaultLuminanceRange",
            false,
        )
        .map_err(|e| format!("Exposure range: {e}"))?;
        if settings.extended_luminance_range {
            settings.auto_exposure_min_brightness = -10.;
            settings.auto_exposure_max_brightness = 20.;
            settings.histogram_log_min = -10.;
            settings.histogram_log_max = 20.;
        }
        if let Some(value) = config
            .values(renderer, "r.DefaultFeature.AutoExposure.Method")
            .last()
            .copied()
        {
            settings.auto_exposure_method = EAutoExposureMethod::parse(value)?;
        }
        if !flag("r.DefaultFeature.AutoExposure", true)
            .map_err(|e| format!("Default exposure: {e}"))?
        {
            let fixed = if settings.extended_luminance_range {
                0.
            } else {
                1.
            };
            settings.auto_exposure_min_brightness = fixed;
            settings.auto_exposure_max_brightness = fixed;
        }
        if let Some(value) = config
            .values(
                "/Script/Engine.RendererSettings",
                "r.DefaultFeature.AutoExposure.Bias",
            )
            .last()
        {
            let bias = value
                .parse::<f32>()
                .map_err(|e| format!("Invalid exposure bias {value}: {e}"))?;
            if !bias.is_finite() {
                return Err(format!("Non-finite exposure bias {value}"));
            }
            settings.auto_exposure_bias = bias;
        }
        if let Some(value) = config
            .values(
                "/Script/Engine.RendererSettings",
                "r.DynamicGlobalIlluminationMethod",
            )
            .last()
        {
            settings.lumen_gi = match *value {
                "1" | "Lumen" => true,
                "0" | "None" | "2" | "Plugin" => false,
                _ => {
                    return Err(format!(
                        "Unrecognized dynamic global illumination method {value}"
                    ));
                }
            };
        }
        settings.lumen_hardware_ray_tracing = flag("r.RayTracing", false)
            .map_err(|e| format!("Project ray tracing: {e}"))?
            && flag("r.Lumen.HardwareRayTracing", false)
                .map_err(|e| format!("Lumen hardware tracing: {e}"))?;
        if let Some(value) = config
            .values("/Script/Engine.RendererSettings", "r.ReflectionMethod")
            .last()
        {
            settings.reflection_method = EReflectionMethod::parse(value)
                .map_err(|e| format!("Read r.ReflectionMethod: {e}"))?;
        }
        Ok(settings)
    }

    /// Reproduce the UE6 film response in the log domain for a single channel.
    pub fn film_curve(&self, linear: f32) -> f32 {
        if linear <= 0. {
            return 0.;
        }
        let slope = self.film_slope.max(0.001);
        let toe = self.film_toe;
        let shoulder = self.film_shoulder;
        let black = self.film_black_clip;
        let white = self.film_white_clip;
        let toe_scale = 1. + black - toe;
        let shoulder_scale = 1. + white - shoulder;
        let gray = 0.18f32;
        let toe_match = if toe > 0.8 {
            (1. - toe - gray) / slope + gray.log10()
        } else {
            let bt = (gray + black) / toe_scale - 1.;
            gray.log10() - 0.5 * ((1. + bt) / (1. - bt)).ln() * (toe_scale / slope)
        };
        let straight_match = (1. - toe) / slope - toe_match;
        let shoulder_match = shoulder / slope - straight_match;
        let log_color = linear.log10() + self.auto_exposure_bias * std::f32::consts::LOG10_2;
        let straight = slope * (log_color + straight_match);
        let toe_color = -black
            + (2. * toe_scale) / (1. + ((-2. * slope / toe_scale) * (log_color - toe_match)).exp());
        let shoulder_color = 1. + white
            - (2. * shoulder_scale)
                / (1. + ((2. * slope / shoulder_scale) * (log_color - shoulder_match)).exp());
        let toe_segment = if log_color < toe_match {
            toe_color
        } else {
            straight
        };
        let shoulder_segment = if log_color > shoulder_match {
            shoulder_color
        } else {
            straight
        };
        let mut blend = ((log_color - toe_match) / (shoulder_match - toe_match)).clamp(0., 1.);
        if shoulder_match < toe_match {
            blend = 1. - blend;
        }
        let blend = (3. - 2. * blend) * blend * blend;
        (toe_segment + (shoulder_segment - toe_segment) * blend).max(0.)
    }

    /// Compute manual white-point luminance from physical camera settings.
    pub fn manual_exposure_luminance(&self, luminance_max: f32) -> f32 {
        if !self.auto_exposure_apply_physical_camera_exposure {
            return luminance_max;
        }
        let ev100 = (self.depth_of_field_fstop
            * self.depth_of_field_fstop
            * self.camera_shutter_speed
            * 100.
            / self.camera_iso.max(1.))
        .max(1e-6)
        .log2();
        luminance_max * ev100.exp2()
    }

    /// Pack a quarter-stop response table covering black through the highlight shoulder.
    pub fn film_table(&self) -> [[f32; 4]; 32] {
        std::array::from_fn(|row| {
            std::array::from_fn(|channel| {
                let stop = (row * 4 + channel) as f32 * 0.25 - 16.;
                self.film_curve(stop.exp2())
            })
        })
    }
}
