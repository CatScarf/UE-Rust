/// Default LUT width used when building unoptimized curve lookup tables (`CurveLUTDefaultWidth`).
pub const CURVE_LUT_DEFAULT_WIDTH: usize = 128;

/// Default error threshold used by `OptimizeLUT` (`DefaultOptimizeThreshold`).
pub const CURVE_DEFAULT_OPTIMIZE_THRESHOLD: f32 = 0.01;

/// Exposed texture resolution baked by `UpdateExposedTexture`.
pub const CURVE_EXPOSED_TEXTURE_WIDTH: usize = 256;

/// HLSL template shader file path matching `NDICurve_TemplateShaderFile`.
pub const NDI_CURVE_TEMPLATE_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceCurveTemplate.ush";

/// Rich curve extrapolation mode matching UE `ERichCurveExtrapolation`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ERichCurveExtrapolation {
    Cycle,
    CycleWithOffset,
    Oscillate,
    Linear,
    #[default]
    Constant,
    None,
}

/// Interpolation mode between curve keys matching UE `ERichCurveInterpMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ERichCurveInterpMode {
    #[default]
    Linear,
    Constant,
    Cubic,
}

/// Single keyframe in a scalar rich curve matching `FRichCurveKey`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraRichCurveKey {
    pub time: f32,
    pub value: f32,
    pub arrive_tangent: f32,
    pub leave_tangent: f32,
    pub interp_mode: ERichCurveInterpMode,
}

/// Scalar rich curve supporting linear, constant, cubic Hermite, and infinity extrapolation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraRichCurve {
    pub keys: Vec<FNiagaraRichCurveKey>,
    pub default_value: f32,
    pub pre_infinity_extrap: ERichCurveExtrapolation,
    pub post_infinity_extrap: ERichCurveExtrapolation,
}

impl FNiagaraRichCurve {
    /// Construct a linear curve from sorted `(time, value)` pairs.
    pub fn from_linear_points(points: &[(f32, f32)]) -> Self {
        let keys = points
            .iter()
            .map(|&(time, value)| FNiagaraRichCurveKey {
                time,
                value,
                arrive_tangent: 0.0,
                leave_tangent: 0.0,
                interp_mode: ERichCurveInterpMode::Linear,
            })
            .collect();
        Self {
            keys,
            default_value: 0.0,
            pre_infinity_extrap: ERichCurveExtrapolation::Constant,
            post_infinity_extrap: ERichCurveExtrapolation::Constant,
        }
    }

    /// Return the number of keys in the curve.
    pub fn get_num_keys(&self) -> usize {
        self.keys.len()
    }

    /// Return the first key time, if non-empty.
    pub fn first_key_time(&self) -> Option<f32> {
        self.keys.first().map(|k| k.time)
    }

    /// Return the last key time, if non-empty.
    pub fn last_key_time(&self) -> Option<f32> {
        self.keys.last().map(|k| k.time)
    }

    /// Evaluate the curve at `in_time` matching UE `FRichCurve::Eval`.
    pub fn eval(&self, in_time: f32) -> f32 {
        let num_keys = self.keys.len();
        if num_keys == 0 {
            return self.default_value;
        }
        if num_keys == 1 {
            return self.keys[0].value;
        }
        let first = self.keys[0];
        let last = self.keys[num_keys - 1];
        if in_time <= first.time {
            return match self.pre_infinity_extrap {
                ERichCurveExtrapolation::Linear => {
                    let dt = self.keys[1].time - first.time;
                    let slope = if dt.abs() > 1e-6 {
                        (self.keys[1].value - first.value) / dt
                    } else {
                        0.0
                    };
                    first.value + slope * (in_time - first.time)
                }
                _ => first.value,
            };
        }
        if in_time >= last.time {
            return match self.post_infinity_extrap {
                ERichCurveExtrapolation::Linear => {
                    let prev = self.keys[num_keys - 2];
                    let dt = last.time - prev.time;
                    let slope = if dt.abs() > 1e-6 {
                        (last.value - prev.value) / dt
                    } else {
                        0.0
                    };
                    last.value + slope * (in_time - last.time)
                }
                _ => last.value,
            };
        }

        let mut seg = 0usize;
        for i in 0..(num_keys - 1) {
            if in_time >= self.keys[i].time && in_time <= self.keys[i + 1].time {
                seg = i;
                break;
            }
        }
        let k0 = self.keys[seg];
        let k1 = self.keys[seg + 1];
        let dt = k1.time - k0.time;
        if dt.abs() <= 1e-8 {
            return k0.value;
        }
        let alpha = ((in_time - k0.time) / dt).clamp(0.0, 1.0);
        match k0.interp_mode {
            ERichCurveInterpMode::Constant => k0.value,
            ERichCurveInterpMode::Linear => k0.value + (k1.value - k0.value) * alpha,
            ERichCurveInterpMode::Cubic => {
                let a2 = alpha * alpha;
                let a3 = a2 * alpha;
                let h00 = 2.0 * a3 - 3.0 * a2 + 1.0;
                let h10 = a3 - 2.0 * a2 + alpha;
                let h01 = -2.0 * a3 + 3.0 * a2;
                let h11 = a3 - a2;
                h00 * k0.value
                    + h10 * dt * k0.leave_tangent
                    + h01 * k1.value
                    + h11 * dt * k1.arrive_tangent
            }
        }
    }
}

/// GPU shader parameters struct matching `FNiagaraDataInterfaceCurveParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraDataInterfaceCurveParameters {
    pub min_time: f32,
    pub max_time: f32,
    pub inv_time_range: f32,
    pub curve_lut_num_minus_one: u32,
    pub lut_offset: Option<u32>,
}

/// Render-thread proxy state matching `FNiagaraDataInterfaceProxyCurveBase`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDataInterfaceProxyCurveBase {
    pub lut_min_time: f32,
    pub lut_max_time: f32,
    pub lut_inv_time_range: f32,
    pub curve_lut_num_minus_one: u32,
    pub lut_offset: Option<u32>,
    pub curve_lut: Vec<f32>,
}

/// Return true if curve extrapolation is ignored by LUT clamping (`IsExtrapolationIgnoredByLUT`).
pub fn is_extrapolation_ignored_by_lut(extrap: ERichCurveExtrapolation) -> bool {
    extrap != ERichCurveExtrapolation::Constant && extrap != ERichCurveExtrapolation::None
}

/// Check whether `resampled_lut` approximates `shader_lut` within `error_threshold` (`PassesErrorThreshold`).
pub fn passes_error_threshold(
    shader_lut: &[f32],
    resampled_lut: &[f32],
    num_elements: usize,
    error_threshold: f32,
) -> bool {
    if num_elements == 0 || shader_lut.len() < num_elements || resampled_lut.len() < num_elements {
        return false;
    }
    let curr_num_samples = shader_lut.len() / num_elements;
    let new_num_samples = resampled_lut.len() / num_elements;
    if curr_num_samples <= 1 {
        return true;
    }
    for i_sample in 0..curr_num_samples {
        let norm_t = i_sample as f32 / (curr_num_samples - 1) as f32;

        let lhs_scaled = norm_t * curr_num_samples as f32;
        let lhs_interp = lhs_scaled - lhs_scaled.floor();
        let lhs_a = (lhs_scaled.floor() as usize).min(curr_num_samples - 1);
        let lhs_b = (lhs_a + 1).min(curr_num_samples - 1);

        let rhs_scaled = norm_t * new_num_samples as f32;
        let rhs_interp = rhs_scaled - rhs_scaled.floor();
        let rhs_a = (rhs_scaled.floor() as usize).min(new_num_samples - 1);
        let rhs_b = (rhs_a + 1).min(new_num_samples - 1);

        for elem in 0..num_elements {
            let lhs_va = shader_lut[lhs_a * num_elements + elem];
            let lhs_vb = shader_lut[lhs_b * num_elements + elem];
            let lhs_val = lhs_va + (lhs_vb - lhs_va) * lhs_interp;

            let rhs_va = resampled_lut[rhs_a * num_elements + elem];
            let rhs_vb = resampled_lut[rhs_b * num_elements + elem];
            let rhs_val = rhs_va + (rhs_vb - rhs_va) * rhs_interp;

            if (lhs_val - rhs_val).abs() > error_threshold {
                return false;
            }
        }
    }
    true
}

/// Base curve data interface state matching UE `UNiagaraDataInterfaceCurveBase`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraDataInterfaceCurveBase {
    pub shader_lut: Vec<f32>,
    pub lut_min_time: f32,
    pub lut_max_time: f32,
    pub lut_inv_time_range: f32,
    pub lut_num_samples_minus_one: f32,
    pub lut_offset: Option<u32>,
    pub use_lut: bool,
    pub expose_curve: bool,
    pub optimize_lut: bool,
    pub override_optimize_threshold: bool,
    pub optimize_threshold: f32,
    pub exposed_name: String,
    pub exposed_texture_rgba: Option<Vec<[f32; 4]>>,
    pub proxy: FNiagaraDataInterfaceProxyCurveBase,
}

impl Default for FNiagaraDataInterfaceCurveBase {
    /// Construct curve base defaults matching `UNiagaraDataInterfaceCurveBase` constructor.
    fn default() -> Self {
        Self {
            shader_lut: Vec::new(),
            lut_min_time: 0.0,
            lut_max_time: 1.0,
            lut_inv_time_range: 1.0,
            lut_num_samples_minus_one: 0.0,
            lut_offset: None,
            use_lut: true,
            expose_curve: false,
            optimize_lut: true,
            override_optimize_threshold: false,
            optimize_threshold: CURVE_DEFAULT_OPTIMIZE_THRESHOLD,
            exposed_name: "Curve".to_string(),
            exposed_texture_rgba: None,
            proxy: FNiagaraDataInterfaceProxyCurveBase::default(),
        }
    }
}

impl FNiagaraDataInterfaceCurveBase {
    /// Normalize world curve time into `[0, 1]` matching `NormalizeTime`.
    pub fn normalize_time(&self, t: f32) -> f32 {
        (t - self.lut_min_time) * self.lut_inv_time_range
    }

    /// Map normalized `[0, 1]` time back to curve domain matching `UnnormalizeTime`.
    pub fn unnormalize_time(&self, t: f32) -> f32 {
        t * (self.lut_max_time - self.lut_min_time) + self.lut_min_time
    }

    /// Reset LUT to a single zeroed sample matching `SetDefaultLUT`.
    pub fn set_default_lut(&mut self, num_elements: usize) {
        self.shader_lut.clear();
        self.shader_lut.resize(num_elements, 0.0);
        self.lut_num_samples_minus_one = 0.0;
    }

    /// Compare two LUT float arrays within `0.0001` tolerance matching `CompareLUTS`.
    pub fn compare_luts(&self, other_lut: &[f32]) -> bool {
        if self.shader_lut.len() != other_lut.len() {
            return false;
        }
        self.shader_lut
            .iter()
            .zip(other_lut.iter())
            .all(|(&a, &b)| (a - b).abs() <= 0.0001)
    }

    /// Rebuild and optionally optimize the LUT + exposed texture matching `UpdateLUT` & `OptimizeLUT`.
    pub fn update_lut_with<F>(&mut self, num_elements: usize, build_lut: F)
    where
        F: Fn(usize) -> Vec<f32>,
    {
        if self.use_lut {
            self.shader_lut = build_lut(CURVE_LUT_DEFAULT_WIDTH);
            if self.optimize_lut && num_elements > 0 {
                let threshold = if self.override_optimize_threshold {
                    self.optimize_threshold
                } else {
                    CURVE_DEFAULT_OPTIMIZE_THRESHOLD
                };
                if threshold > 0.0 {
                    let curr_samples = self.shader_lut.len() / num_elements;
                    for new_samples in 1..curr_samples {
                        let resampled = build_lut(new_samples);
                        if passes_error_threshold(
                            &self.shader_lut,
                            &resampled,
                            num_elements,
                            threshold,
                        ) {
                            self.shader_lut = resampled;
                            break;
                        }
                    }
                }
            }
            if !self.shader_lut.is_empty() && num_elements > 0 {
                self.lut_num_samples_minus_one =
                    ((self.shader_lut.len() / num_elements).saturating_sub(1)) as f32;
            }
        }
        if !self.use_lut || self.shader_lut.is_empty() {
            self.set_default_lut(num_elements);
        }
        self.update_exposed_texture_with(num_elements, &build_lut);
        self.push_to_render_thread();
    }

    /// Bake a 256x1 RGBA texture when `expose_curve` is enabled matching `UpdateExposedTexture`.
    pub fn update_exposed_texture_with<F>(&mut self, num_elements: usize, build_lut: &F)
    where
        F: Fn(usize) -> Vec<f32>,
    {
        if !self.expose_curve || num_elements == 0 {
            self.exposed_texture_rgba = None;
            return;
        }
        let temp_lut = build_lut(CURVE_EXPOSED_TEXTURE_WIDTH);
        let mut texels = Vec::with_capacity(CURVE_EXPOSED_TEXTURE_WIDTH);
        for i in 0..CURVE_EXPOSED_TEXTURE_WIDTH {
            let base = i * num_elements;
            let r = temp_lut[base];
            let g = if num_elements >= 2 {
                temp_lut[base + 1]
            } else {
                1.0
            };
            let b = if num_elements >= 3 {
                temp_lut[base + 2]
            } else {
                1.0
            };
            let a = if num_elements >= 4 {
                temp_lut[base + 3]
            } else {
                1.0
            };
            texels.push([r, g, b, a]);
        }
        self.exposed_texture_rgba = Some(texels);
    }

    /// Append LUT into a shared static GPU float buffer when eligible matching `CacheStaticBuffers`.
    pub fn cache_static_buffers(
        &mut self,
        static_gpu_float_buffer: &mut Vec<f32>,
        is_external_di: bool,
        used_by_gpu: bool,
    ) {
        self.lut_offset = None;
        if used_by_gpu && !is_external_di {
            let offset = static_gpu_float_buffer.len() as u32;
            static_gpu_float_buffer.extend_from_slice(&self.shader_lut);
            self.lut_offset = Some(offset);
        }
        self.push_to_render_thread();
    }

    /// Push LUT metadata and buffer to render-thread proxy matching `PushToRenderThreadImpl`.
    pub fn push_to_render_thread(&mut self) {
        self.proxy.lut_min_time = self.lut_min_time;
        self.proxy.lut_max_time = self.lut_max_time;
        self.proxy.lut_inv_time_range = self.lut_inv_time_range;
        self.proxy.curve_lut_num_minus_one = self.lut_num_samples_minus_one as u32;
        self.proxy.lut_offset = self.lut_offset;
        self.proxy.curve_lut = if self.lut_offset.is_none() {
            self.shader_lut.clone()
        } else {
            Vec::new()
        };
    }

    /// Populate GPU shader parameters matching `SetShaderParameters`.
    pub fn set_shader_parameters(&self) -> FNiagaraDataInterfaceCurveParameters {
        FNiagaraDataInterfaceCurveParameters {
            min_time: self.proxy.lut_min_time,
            max_time: self.proxy.lut_max_time,
            inv_time_range: self.proxy.lut_inv_time_range,
            curve_lut_num_minus_one: self.proxy.curve_lut_num_minus_one,
            lut_offset: self.proxy.lut_offset,
        }
    }

    /// Collect validation errors and extrapolation warnings matching `GetErrors` and `GetFeedback`.
    pub fn collect_feedback(
        &self,
        is_gpu_sim: bool,
        named_curves: &[(&str, &FNiagaraRichCurve)],
    ) -> (Vec<String>, Vec<String>) {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        if is_gpu_sim && !self.use_lut {
            errors.push(
                "This Data Interface must have bUseLUT set to true for GPU sims.".to_string(),
            );
        }
        if self.use_lut {
            let mut affected = Vec::new();
            for &(name, curve) in named_curves {
                if curve.get_num_keys() > 1
                    && (is_extrapolation_ignored_by_lut(curve.pre_infinity_extrap)
                        || is_extrapolation_ignored_by_lut(curve.post_infinity_extrap))
                {
                    affected.push(if name.is_empty() { "the curve" } else { name });
                }
            }
            if !affected.is_empty() {
                warnings.push(format!(
                    "Curve extrapolation ignored by LUT for: {}",
                    affected.join(", ")
                ));
            }
        }
        (errors, warnings)
    }
}
