use crate::niagara_data_interface_curve_base_impl::{
    FNiagaraDataInterfaceCurveBase, FNiagaraRichCurve,
};

/// VM and HLSL function name matching `UNiagaraDataInterfaceVectorCurve::SampleCurveName`.
pub const SAMPLE_VECTOR_CURVE_NAME: &str = "SampleVectorCurve";

/// Number of float elements per LUT entry for Vector3 curves.
pub const VECTOR_CURVE_LUT_ELEMS: usize = 3;

/// External curve asset payload supported by `UNiagaraDataInterfaceVectorCurve::SyncCurvesToAsset`.
#[derive(Clone, Debug, PartialEq)]
pub enum FVectorCurveAssetSource {
    FloatCurve(FNiagaraRichCurve),
    VectorCurve([FNiagaraRichCurve; 3]),
    ColorCurve([FNiagaraRichCurve; 4]),
}

/// 3D vector curve data interface matching UE `UNiagaraDataInterfaceVectorCurve`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceVectorCurve {
    pub base: FNiagaraDataInterfaceCurveBase,
    pub x_curve: FNiagaraRichCurve,
    pub y_curve: FNiagaraRichCurve,
    pub z_curve: FNiagaraRichCurve,
}

impl Default for UNiagaraDataInterfaceVectorCurve {
    /// Construct a default Vector3 curve DI matching `UNiagaraDataInterfaceVectorCurve`.
    fn default() -> Self {
        let mut base = FNiagaraDataInterfaceCurveBase {
            exposed_name: "Vector3 Curve".to_string(),
            ..Default::default()
        };
        base.set_default_lut(VECTOR_CURVE_LUT_ELEMS);
        Self {
            base,
            x_curve: FNiagaraRichCurve::default(),
            y_curve: FNiagaraRichCurve::default(),
            z_curve: FNiagaraRichCurve::default(),
        }
    }
}

impl UNiagaraDataInterfaceVectorCurve {
    /// Construct a Vector3 curve DI from X/Y/Z rich curves and build its LUT.
    pub fn new(
        x_curve: FNiagaraRichCurve,
        y_curve: FNiagaraRichCurve,
        z_curve: FNiagaraRichCurve,
    ) -> Self {
        let mut di = Self {
            x_curve,
            y_curve,
            z_curve,
            ..Self::default()
        };
        di.update_lut();
        di
    }

    /// Synchronize X/Y/Z curves from an external float, vector, or color curve asset (`SyncCurvesToAsset`).
    pub fn sync_curves_to_asset(&mut self, asset: &FVectorCurveAssetSource) {
        match asset {
            FVectorCurveAssetSource::FloatCurve(c) => {
                self.x_curve = c.clone();
                self.y_curve = c.clone();
                self.z_curve = c.clone();
            }
            FVectorCurveAssetSource::VectorCurve(curves) => {
                self.x_curve = curves[0].clone();
                self.y_curve = curves[1].clone();
                self.z_curve = curves[2].clone();
            }
            FVectorCurveAssetSource::ColorCurve(curves) => {
                self.x_curve = curves[0].clone();
                self.y_curve = curves[1].clone();
                self.z_curve = curves[2].clone();
            }
        }
        self.update_lut();
    }

    /// Recompute `[lut_min_time, lut_max_time]` across X/Y/Z keys (`UpdateTimeRanges`).
    pub fn update_time_ranges(&mut self) {
        if self.x_curve.get_num_keys() > 0
            || self.y_curve.get_num_keys() > 0
            || self.z_curve.get_num_keys() > 0
        {
            let mut min_t = f32::MAX;
            let mut max_t = -f32::MAX;
            for c in [&self.x_curve, &self.y_curve, &self.z_curve] {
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

    /// Rebuild and optimize the 3-component LUT matching `UpdateLUT`.
    pub fn update_lut(&mut self) {
        self.update_time_ranges();
        let xc = self.x_curve.clone();
        let yc = self.y_curve.clone();
        let zc = self.z_curve.clone();
        let min_t = self.base.lut_min_time;
        let max_t = self.base.lut_max_time;
        self.base.update_lut_with(VECTOR_CURVE_LUT_ELEMS, |n| {
            let inv = if n > 1 { 1.0 / (n - 1) as f32 } else { 0.0 };
            let mut lut = Vec::with_capacity(n * VECTOR_CURVE_LUT_ELEMS);
            for i in 0..n {
                let t = (i as f32 * inv) * (max_t - min_t) + min_t;
                lut.push(xc.eval(t));
                lut.push(yc.eval(t));
                lut.push(zc.eval(t));
            }
            lut
        });
    }

    /// Sample the Vector3 curve at `x` using either LUT or exact curve evaluation (`SampleCurveInternal`).
    pub fn sample_curve(&self, x: f32) -> [f32; 3] {
        if !self.base.use_lut || self.base.shader_lut.len() < VECTOR_CURVE_LUT_ELEMS {
            return [
                self.x_curve.eval(x),
                self.y_curve.eval(x),
                self.z_curve.eval(x),
            ];
        }
        let max_idx = self.base.lut_num_samples_minus_one;
        let remapped = (self.base.normalize_time(x) * max_idx).clamp(0.0, max_idx);
        let prev = remapped.trunc();
        let next = if prev < max_idx { prev + 1.0 } else { prev };
        let interp = remapped - prev;
        let a = (prev as usize) * VECTOR_CURVE_LUT_ELEMS;
        let b = (next as usize) * VECTOR_CURVE_LUT_ELEMS;
        [
            self.base.shader_lut[a] + (self.base.shader_lut[b] - self.base.shader_lut[a]) * interp,
            self.base.shader_lut[a + 1]
                + (self.base.shader_lut[b + 1] - self.base.shader_lut[a + 1]) * interp,
            self.base.shader_lut[a + 2]
                + (self.base.shader_lut[b + 2] - self.base.shader_lut[a + 2]) * interp,
        ]
    }

    /// Batch-sample Vector3 curve for VM instances matching `SampleCurve`.
    pub fn sample_curve_batch(
        &self,
        times: &[f32],
        out_x: &mut [f32],
        out_y: &mut [f32],
        out_z: &mut [f32],
    ) {
        for (((&t, ox), oy), oz) in times
            .iter()
            .zip(out_x.iter_mut())
            .zip(out_y.iter_mut())
            .zip(out_z.iter_mut())
        {
            let v = self.sample_curve(t);
            *ox = v[0];
            *oy = v[1];
            *oz = v[2];
        }
    }

    /// Return whether HLSL supports `function_name` matching `GetFunctionHLSL`.
    pub fn supports_function_hlsl(&self, function_name: &str) -> bool {
        function_name == SAMPLE_VECTOR_CURVE_NAME
    }
}
