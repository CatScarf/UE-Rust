use crate::niagara_data_interface_curve_base_impl::{
    FNiagaraDataInterfaceCurveBase, FNiagaraRichCurve,
};

/// VM and HLSL function name matching `UNiagaraDataInterfaceVector2DCurve::SampleCurveName`.
pub const SAMPLE_VECTOR2D_CURVE_NAME: &str = "SampleVector2DCurve";

/// Number of float elements per LUT entry for Vector2D curves.
pub const VECTOR2D_CURVE_LUT_ELEMS: usize = 2;

/// 2D vector curve data interface matching UE `UNiagaraDataInterfaceVector2DCurve`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceVector2DCurve {
    pub base: FNiagaraDataInterfaceCurveBase,
    pub x_curve: FNiagaraRichCurve,
    pub y_curve: FNiagaraRichCurve,
}

impl Default for UNiagaraDataInterfaceVector2DCurve {
    /// Construct a default Vector2D curve DI matching `UNiagaraDataInterfaceVector2DCurve`.
    fn default() -> Self {
        let mut base = FNiagaraDataInterfaceCurveBase {
            exposed_name: "Vector2 Curve".to_string(),
            ..Default::default()
        };
        base.set_default_lut(VECTOR2D_CURVE_LUT_ELEMS);
        Self {
            base,
            x_curve: FNiagaraRichCurve::default(),
            y_curve: FNiagaraRichCurve::default(),
        }
    }
}

impl UNiagaraDataInterfaceVector2DCurve {
    /// Construct a Vector2D curve DI from X and Y rich curves and build its LUT.
    pub fn new(x_curve: FNiagaraRichCurve, y_curve: FNiagaraRichCurve) -> Self {
        let mut di = Self {
            x_curve,
            y_curve,
            ..Self::default()
        };
        di.update_lut();
        di
    }

    /// Recompute `[lut_min_time, lut_max_time]` across X and Y keys (`UpdateTimeRanges`).
    pub fn update_time_ranges(&mut self) {
        if self.x_curve.get_num_keys() > 0 || self.y_curve.get_num_keys() > 0 {
            let mut min_t = f32::MAX;
            let mut max_t = -f32::MAX;
            for c in [&self.x_curve, &self.y_curve] {
                if let Some(t) = c.first_key_time() {
                    min_t = min_t.min(t);
                }
                if let Some(t) = c.last_key_time() {
                    max_t = max_t.max(t);
                }
            }
            self.base.lut_min_time = min_t;
            self.base.lut_max_time = max_t;
            let range = max_t - min_t;
            self.base.lut_inv_time_range = if range.abs() > 1e-8 { 1.0 / range } else { 1.0 };
        } else {
            self.base.lut_min_time = 0.0;
            self.base.lut_max_time = 1.0;
            self.base.lut_inv_time_range = 1.0;
        }
    }

    /// Sample X and Y curves into an interleaved LUT matching `BuildLUT`.
    pub fn build_lut(&self, num_entries: usize) -> Vec<f32> {
        let inv_factor = if num_entries > 1 {
            1.0 / (num_entries - 1) as f32
        } else {
            0.0
        };
        let mut out = Vec::with_capacity(num_entries * VECTOR2D_CURVE_LUT_ELEMS);
        for i in 0..num_entries {
            let x = self.base.unnormalize_time(i as f32 * inv_factor);
            out.push(self.x_curve.eval(x));
            out.push(self.y_curve.eval(x));
        }
        out
    }

    /// Update time ranges, rebuild/optimize LUT, and sync proxy (`UpdateLUT`).
    pub fn update_lut(&mut self) {
        self.update_time_ranges();
        let x_curve = self.x_curve.clone();
        let y_curve = self.y_curve.clone();
        let min_t = self.base.lut_min_time;
        let max_t = self.base.lut_max_time;
        self.base.update_lut_with(VECTOR2D_CURVE_LUT_ELEMS, |n| {
            let inv = if n > 1 { 1.0 / (n - 1) as f32 } else { 0.0 };
            let mut lut = Vec::with_capacity(n * VECTOR2D_CURVE_LUT_ELEMS);
            for i in 0..n {
                let t = (i as f32 * inv) * (max_t - min_t) + min_t;
                lut.push(x_curve.eval(t));
                lut.push(y_curve.eval(t));
            }
            lut
        });
    }

    /// Sample the Vector2D curve at `x` using either LUT or exact curve evaluation (`SampleCurveInternal`).
    pub fn sample_curve(&self, x: f32) -> [f32; 2] {
        if !self.base.use_lut || self.base.shader_lut.len() < VECTOR2D_CURVE_LUT_ELEMS {
            return [self.x_curve.eval(x), self.y_curve.eval(x)];
        }
        let max_idx = self.base.lut_num_samples_minus_one;
        let remapped = (self.base.normalize_time(x) * max_idx).clamp(0.0, max_idx);
        let prev = remapped.trunc();
        let next = if prev < max_idx { prev + 1.0 } else { prev };
        let interp = remapped - prev;
        let a_idx = (prev as usize) * VECTOR2D_CURVE_LUT_ELEMS;
        let b_idx = (next as usize) * VECTOR2D_CURVE_LUT_ELEMS;
        [
            self.base.shader_lut[a_idx]
                + (self.base.shader_lut[b_idx] - self.base.shader_lut[a_idx]) * interp,
            self.base.shader_lut[a_idx + 1]
                + (self.base.shader_lut[b_idx + 1] - self.base.shader_lut[a_idx + 1]) * interp,
        ]
    }

    /// Batch-sample Vector2D curve for VM instances matching `SampleCurve`.
    pub fn sample_curve_batch(&self, times: &[f32], out_x: &mut [f32], out_y: &mut [f32]) {
        for ((&t, ox), oy) in times.iter().zip(out_x.iter_mut()).zip(out_y.iter_mut()) {
            let v = self.sample_curve(t);
            *ox = v[0];
            *oy = v[1];
        }
    }

    /// Return whether HLSL supports `function_name` matching `GetFunctionHLSL`.
    pub fn supports_function_hlsl(&self, function_name: &str) -> bool {
        function_name == SAMPLE_VECTOR2D_CURVE_NAME
    }
}
