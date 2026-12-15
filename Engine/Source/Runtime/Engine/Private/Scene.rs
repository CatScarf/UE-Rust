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

#[derive(Clone, Copy, Debug)]
pub struct FPostProcessSettings {
    pub lumen_gi: bool,
    pub lumen_hardware_ray_tracing: bool,
    pub lumen_final_gather_quality: f32,
    pub lumen_final_gather_lighting_update_speed: f32,
    pub lumen_scene_detail: f32,
    pub lumen_diffuse_color_boost: f32,
    pub lumen_scene_lighting_quality: f32,
    pub lumen_scene_lighting_update_speed: f32,
    pub lumen_max_trace_distance: f32,
    pub lumen_reflection_quality: f32,
    pub reflection_method: EReflectionMethod,
    pub lumen_reflections_screen_traces: bool,
    pub lumen_max_roughness_to_trace_reflections: f32,
    pub screen_space_reflection_intensity: f32,
    pub screen_space_reflection_max_roughness: f32,
    pub screen_space_reflection_quality: f32,
    pub expand_gamut: f32,
    pub blue_correction: f32,
    pub bloom_intensity: f32,
    pub bloom_gaussian_intensity: f32,
    pub bloom_threshold: f32,
    pub bloom_size_scale: f32,
    pub bloom_sizes: [f32; 6],
    pub bloom_tints: [[f32; 3]; 6],
    pub vignette_intensity: f32,
    pub film_slope: f32,
    pub film_toe: f32,
    pub film_shoulder: f32,
    pub film_black_clip: f32,
    pub film_white_clip: f32,
    pub auto_exposure_bias: f32,
    pub auto_exposure_bias_curve: Option<crate::post_process_volume::FExposureCompensationCurve>,
    pub histogram_exposure: bool,
    pub extended_luminance_range: bool,
    pub auto_exposure_low_percent: f32,
    pub auto_exposure_high_percent: f32,
    pub auto_exposure_min_brightness: f32,
    pub auto_exposure_max_brightness: f32,
    pub auto_exposure_speed_up: f32,
    pub auto_exposure_speed_down: f32,
    pub histogram_log_min: f32,
    pub histogram_log_max: f32,
}

impl Default for FPostProcessSettings {
    /// Initialize the film response and exposure compensation for a new view.
    fn default() -> Self {
        Self {
            lumen_gi: false,
            lumen_hardware_ray_tracing: false,
            lumen_final_gather_quality: 1.,
            lumen_final_gather_lighting_update_speed: 1.,
            lumen_scene_detail: 1.,
            lumen_diffuse_color_boost: 1.,
            lumen_scene_lighting_quality: 1.,
            lumen_scene_lighting_update_speed: 1.,
            lumen_max_trace_distance: 20000.,
            lumen_reflection_quality: 1.,
            reflection_method: EReflectionMethod::default(),
            lumen_reflections_screen_traces: true,
            lumen_max_roughness_to_trace_reflections: 0.4,
            screen_space_reflection_intensity: 100.,
            screen_space_reflection_max_roughness: 0.6,
            screen_space_reflection_quality: 50.,
            expand_gamut: 1.,
            blue_correction: 0.6,
            bloom_intensity: 0.675,
            bloom_gaussian_intensity: 1.,
            bloom_threshold: -1.,
            bloom_size_scale: 4.,
            bloom_sizes: [0.3, 1., 2., 10., 30., 64.],
            bloom_tints: [0.3465, 0.138, 0.1176, 0.066, 0.066, 0.061].map(|x| [x; 3]),
            vignette_intensity: 0.4,
            film_slope: 0.88,
            film_toe: 0.55,
            film_shoulder: 0.26,
            film_black_clip: 0.,
            film_white_clip: 0.04,
            auto_exposure_bias: 1.,
            auto_exposure_bias_curve: None,
            histogram_exposure: true,
            extended_luminance_range: false,
            auto_exposure_low_percent: 10.,
            auto_exposure_high_percent: 90.,
            auto_exposure_min_brightness: 0.03,
            auto_exposure_max_brightness: 8.,
            auto_exposure_speed_up: 3.,
            auto_exposure_speed_down: 1.,
            histogram_log_min: -8.,
            histogram_log_max: 4.,
        }
    }
}

impl FPostProcessSettings {
    /// Read the project exposure compensation from renderer settings.
    pub fn from_config(config: &ue_core::config::FConfigFile) -> Result<Self, String> {
        let mut settings = Self::default();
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
        settings.histogram_exposure = match config
            .values(renderer, "r.DefaultFeature.AutoExposure.Method")
            .last()
            .copied()
        {
            Some("0" | "AEM_Histogram") | None => true,
            Some("1" | "AEM_Basic" | "2" | "AEM_Manual") => false,
            Some(other) => return Err(format!("Unknown exposure method {other}")),
        };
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
