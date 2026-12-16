use crate::niagara_data_interface_curve_base_impl::{
    FNiagaraDataInterfaceCurveBase, FNiagaraRichCurve,
};

/// VM and HLSL function name matching `UNiagaraDataInterfaceVector4Curve::SampleCurveName`.
pub const SAMPLE_VECTOR4_CURVE_NAME: &str = "SampleColorCurve";

/// Number of float elements per LUT entry for Vector4 curves.
pub const VECTOR4_CURVE_LUT_ELEMS: usize = 4;

/// 4D vector curve data interface matching UE `UNiagaraDataInterfaceVector4Curve`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceVector4Curve {
    pub base: FNiagaraDataInterfaceCurveBase,
    pub x_curve: FNiagaraRichCurve,
    pub y_curve: FNiagaraRichCurve,
    pub z_curve: FNiagaraRichCurve,
    pub w_curve: FNiagaraRichCurve,
}

impl Default for UNiagaraDataInterfaceVector4Curve {
    /// Construct a default Vector4 curve DI matching `UNiagaraDataInterfaceVector4Curve`.
    fn default() -> Self {
        let mut base = FNiagaraDataInterfaceCurveBase {
            exposed_name: "Vector4 Curve".to_string(),
            ..Default::default()
        };
        base.set_default_lut(VECTOR4_CURVE_LUT_ELEMS);
        Self {
            base,
            x_curve: FNiagaraRichCurve::default(),
            y_curve: FNiagaraRichCurve::default(),
            z_curve: FNiagaraRichCurve::default(),
            w_curve: FNiagaraRichCurve::default(),
        }
    }
}

impl UNiagaraDataInterfaceVector4Curve {
    /// Construct a Vector4 curve DI from X/Y/Z/W rich curves and build its LUT.
    pub fn new(
        x_curve: FNiagaraRichCurve,
        y_curve: FNiagaraRichCurve,
        z_curve: FNiagaraRichCurve,
        w_curve: FNiagaraRichCurve,
    ) -> Self {
        let mut di = Self {
            x_curve,
            y_curve,
            z_curve,
            w_curve,
            ..Self::default()
        };
        di.update_lut();
        di
    }

    /// Recompute `[lut_min_time, lut_max_time]` across X/Y/Z/W keys (`UpdateTimeRanges`).
    pub fn update_time_ranges(&mut self) {
        if self.x_curve.get_num_keys() > 0
            || self.y_curve.get_num_keys() > 0
            || self.z_curve.get_num_keys() > 0
            || self.w_curve.get_num_keys() > 0
        {
            let mut min_t = f32::MAX;
            let mut max_t = -f32::MAX;
            for c in [&self.x_curve, &self.y_curve, &self.z_curve, &self.w_curve] {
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

    /// Rebuild and optimize the 4-component LUT matching `UpdateLUT`.
    pub fn update_lut(&mut self) {
        self.update_time_ranges();
        let xc = self.x_curve.clone();
        let yc = self.y_curve.clone();
        let zc = self.z_curve.clone();
        let wc = self.w_curve.clone();
        let min_t = self.base.lut_min_time;
        let max_t = self.base.lut_max_time;
        self.base.update_lut_with(VECTOR4_CURVE_LUT_ELEMS, |n| {
            let inv = if n > 1 { 1.0 / (n - 1) as f32 } else { 0.0 };
            let mut lut = Vec::with_capacity(n * VECTOR4_CURVE_LUT_ELEMS);
            for i in 0..n {
                let t = (i as f32 * inv) * (max_t - min_t) + min_t;
                lut.push(xc.eval(t));
                lut.push(yc.eval(t));
                lut.push(zc.eval(t));
                lut.push(wc.eval(t));
            }
            lut
        });
    }

    /// Sample the Vector4 curve at `x` using either LUT or exact curve evaluation (`SampleCurveInternal`).
    pub fn sample_curve(&self, x: f32) -> [f32; 4] {
        if !self.base.use_lut || self.base.shader_lut.len() < VECTOR4_CURVE_LUT_ELEMS {
            return [
                self.x_curve.eval(x),
                self.y_curve.eval(x),
                self.z_curve.eval(x),
                self.w_curve.eval(x),
            ];
        }
        let max_idx = self.base.lut_num_samples_minus_one;
        let remapped = (self.base.normalize_time(x) * max_idx).clamp(0.0, max_idx);
        let prev = remapped.trunc();
        let next = if prev < max_idx { prev + 1.0 } else { prev };
        let interp = remapped - prev;
        let a = (prev as usize) * VECTOR4_CURVE_LUT_ELEMS;
        let b = (next as usize) * VECTOR4_CURVE_LUT_ELEMS;
        [
            self.base.shader_lut[a] + (self.base.shader_lut[b] - self.base.shader_lut[a]) * interp,
            self.base.shader_lut[a + 1]
                + (self.base.shader_lut[b + 1] - self.base.shader_lut[a + 1]) * interp,
            self.base.shader_lut[a + 2]
                + (self.base.shader_lut[b + 2] - self.base.shader_lut[a + 2]) * interp,
            self.base.shader_lut[a + 3]
                + (self.base.shader_lut[b + 3] - self.base.shader_lut[a + 3]) * interp,
        ]
    }

    /// Batch-sample Vector4 curve for VM instances matching `SampleCurve`.
    pub fn sample_curve_batch(
        &self,
        times: &[f32],
        out_r: &mut [f32],
        out_g: &mut [f32],
        out_b: &mut [f32],
        out_a: &mut [f32],
    ) {
        for ((((&t, r), g), b), a) in times
            .iter()
            .zip(out_r.iter_mut())
            .zip(out_g.iter_mut())
            .zip(out_b.iter_mut())
            .zip(out_a.iter_mut())
        {
            let v = self.sample_curve(t);
            *r = v[0];
            *g = v[1];
            *b = v[2];
            *a = v[3];
        }
    }

    /// Return whether HLSL supports `function_name` matching `GetFunctionHLSL`.
    pub fn supports_function_hlsl(&self, function_name: &str) -> bool {
        function_name == SAMPLE_VECTOR4_CURVE_NAME
    }
}
