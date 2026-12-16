use crate::niagara_system_static_buffers::FNiagaraSystemStaticBuffers;

/// Default LUT error threshold.
pub const DEFAULT_OPTIMIZE_THRESHOLD: f32 = 0.01;
/// Default number of LUT samples.
pub const CURVE_LUT_DEFAULT_WIDTH: i32 = 128;

/// Shared LUT state and editor logic for Niagara curve data interfaces.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceCurveBase {
    pub curve_num_elems: i32,
    pub shader_lut: Vec<f32>,
    pub lut_min_time: f32,
    pub lut_max_time: f32,
    pub lut_inv_time_range: f32,
    pub lut_num_samples_minus_one: f32,
    pub lut_offset: i32,
    pub b_use_lut: bool,
    pub b_expose_curve: bool,
    pub b_optimize_lut: bool,
    pub b_override_optimize_threshold: bool,
    pub has_editor_data: bool,
    pub optimize_threshold: f32,
    pub exposed_name: String,
}

impl Default for UNiagaraDataInterfaceCurveBase {
    /// Create the engine default curve base state.
    fn default() -> Self {
        Self {
            curve_num_elems: 1,
            shader_lut: Vec::new(),
            lut_min_time: 0.0,
            lut_max_time: 1.0,
            lut_inv_time_range: 1.0,
            lut_num_samples_minus_one: 0.0,
            lut_offset: -1,
            b_use_lut: true,
            b_expose_curve: false,
            b_optimize_lut: true,
            b_override_optimize_threshold: false,
            has_editor_data: true,
            optimize_threshold: DEFAULT_OPTIMIZE_THRESHOLD,
            exposed_name: "Curve".to_string(),
        }
    }
}

impl UNiagaraDataInterfaceCurveBase {
    /// Create a curve base for a channel count.
    pub fn new(curve_num_elems: i32) -> Self {
        Self {
            curve_num_elems,
            ..Self::default()
        }
    }

    /// Return the minimum LUT sample time.
    pub fn get_min_time(&self) -> f32 {
        self.lut_min_time
    }

    /// Return the maximum LUT sample time.
    pub fn get_max_time(&self) -> f32 {
        self.lut_max_time
    }

    /// Return the inverse time range.
    pub fn get_inv_time_range(&self) -> f32 {
        self.lut_inv_time_range
    }

    /// Normalize a time into the zero-to-one LUT domain.
    pub fn normalize_time(&self, t: f32) -> f32 {
        (t - self.lut_min_time) * self.lut_inv_time_range
    }

    /// Unnormalize a zero-to-one value back into curve time.
    pub fn unnormalize_time(&self, t: f32) -> f32 {
        (t / self.lut_inv_time_range) + self.lut_min_time
    }

    /// Replace the LUT with a zero-filled default of one element stride.
    pub fn set_default_lut(&mut self) {
        self.shader_lut = vec![0.0; self.curve_num_elems.max(0) as usize];
        self.lut_num_samples_minus_one = 0.0;
    }

    /// Compare another LUT with the configured absolute tolerance.
    pub fn compare_luts(&self, other_lut: &[f32]) -> bool {
        self.shader_lut.len() == other_lut.len()
            && self
                .shader_lut
                .iter()
                .zip(other_lut.iter())
                .all(|(a, b)| (a - b).abs() <= 0.0001)
    }

    /// Rebuild, optionally optimize and install the shader LUT.
    pub fn update_lut<F: Fn(i32) -> Vec<f32>>(&mut self, build_lut: F) {
        if self.b_use_lut {
            self.shader_lut = build_lut(CURVE_LUT_DEFAULT_WIDTH);
            self.optimize_lut(&build_lut);
            let samples = self.shader_lut.len() as i32 / self.curve_num_elems.max(1);
            self.lut_num_samples_minus_one = (samples - 1).max(0) as f32;
        }
        if !self.b_use_lut || self.shader_lut.is_empty() {
            self.set_default_lut();
        }
    }

    /// Reduce LUT samples while keeping interpolation error under the threshold.
    pub fn optimize_lut<F: Fn(i32) -> Vec<f32>>(&mut self, build_lut: &F) {
        if !self.b_optimize_lut {
            return;
        }
        let error_threshold = if self.b_override_optimize_threshold {
            self.optimize_threshold
        } else {
            DEFAULT_OPTIMIZE_THRESHOLD
        };
        if error_threshold <= 0.0 {
            return;
        }
        let num_elements = self.curve_num_elems.max(1);
        if !self.shader_lut.len().is_multiple_of(num_elements as usize) {
            return;
        }
        let current_num_samples = self.shader_lut.len() as i32 / num_elements;
        for new_num_samples in 1..current_num_samples {
            let resampled = build_lut(new_num_samples);
            if passes_error_threshold(&self.shader_lut, &resampled, num_elements, error_threshold) {
                self.shader_lut = resampled;
                break;
            }
        }
    }

    /// Cache the LUT in the shared static GPU buffers when appropriate.
    pub fn cache_static_buffers(
        &mut self,
        static_buffers: &mut FNiagaraSystemStaticBuffers,
        b_is_external_data_interface: bool,
        b_used_by_gpu: bool,
    ) -> i32 {
        self.lut_offset = -1;
        if b_used_by_gpu && !b_is_external_data_interface {
            self.lut_offset = static_buffers.add_gpu_data(&self.shader_lut) as i32;
        }
        self.lut_offset
    }
}

/// Return whether two LUTs agree within an interpolation error threshold.
pub fn passes_error_threshold(
    shader_lut: &[f32],
    resampled_lut: &[f32],
    num_elements: i32,
    error_threshold: f32,
) -> bool {
    if num_elements <= 0 {
        return false;
    }
    let current_num_samples = shader_lut.len() as i32 / num_elements;
    let new_num_samples = resampled_lut.len() as i32 / num_elements;
    if current_num_samples < 2 || new_num_samples < 2 {
        return false;
    }
    for sample in 0..current_num_samples {
        let normalized = sample as f32 / (current_num_samples - 1) as f32;
        let lhs_interp = (normalized * current_num_samples as f32).fract();
        let lhs_a =
            ((normalized * current_num_samples as f32).floor() as i32).min(current_num_samples - 1);
        let lhs_b = (lhs_a + 1).min(current_num_samples - 1);
        let rhs_interp = (normalized * new_num_samples as f32).fract();
        let rhs_a = ((normalized * new_num_samples as f32).floor() as i32).min(new_num_samples - 1);
        let rhs_b = (rhs_a + 1).min(new_num_samples - 1);
        for element in 0..num_elements {
            let lhs = lerp(
                shader_lut[(lhs_a * num_elements + element) as usize],
                shader_lut[(lhs_b * num_elements + element) as usize],
                lhs_interp,
            );
            let rhs = lerp(
                resampled_lut[(rhs_a * num_elements + element) as usize],
                resampled_lut[(rhs_b * num_elements + element) as usize],
                rhs_interp,
            );
            if (lhs - rhs).abs() > error_threshold {
                return false;
            }
        }
    }
    true
}

/// Linear interpolation matching FMath::Lerp.
fn lerp(a: f32, b: f32, alpha: f32) -> f32 {
    a + (b - a) * alpha
}
