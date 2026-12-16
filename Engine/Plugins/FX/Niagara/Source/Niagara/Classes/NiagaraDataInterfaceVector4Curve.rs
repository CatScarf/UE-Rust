use crate::niagara_data_interface_curve_base::UNiagaraDataInterfaceCurveBase;
use crate::niagara_data_interface_vector_curve::FRichCurve;
use crate::vector_vm::FVectorVMExternalFunctionContext;

/// Niagara data interface sampling a four-channel vector/color curve.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceVector4Curve {
    pub base: UNiagaraDataInterfaceCurveBase,
    pub x_curve: FRichCurve,
    pub y_curve: FRichCurve,
    pub z_curve: FRichCurve,
    pub w_curve: FRichCurve,
}

impl Default for UNiagaraDataInterfaceVector4Curve {
    /// Create the default four-channel curve interface.
    fn default() -> Self {
        let mut base = UNiagaraDataInterfaceCurveBase::new(4);
        base.exposed_name = "Vector4 Curve".to_string();
        base.set_default_lut();
        Self {
            base,
            x_curve: FRichCurve::default(),
            y_curve: FRichCurve::default(),
            z_curve: FRichCurve::default(),
            w_curve: FRichCurve::default(),
        }
    }
}

impl UNiagaraDataInterfaceVector4Curve {
    /// Construct an empty four-channel curve data interface.
    pub fn new() -> Self {
        Self::default()
    }

    /// Recompute LUT domain bounds from whichever component curves hold keys.
    pub fn update_time_ranges(&mut self) {
        let curves = [&self.x_curve, &self.y_curve, &self.z_curve, &self.w_curve];
        let mut lut_min = f32::MAX;
        let mut lut_max = -f32::MAX;
        let mut any = false;
        for curve in curves {
            if curve.get_num_keys() > 0 {
                any = true;
                lut_min = lut_min.min(curve.get_first_key_time());
                lut_max = lut_max.max(curve.get_last_key_time());
            }
        }
        if any {
            let range = lut_max - lut_min;
            self.base.lut_min_time = lut_min;
            self.base.lut_max_time = lut_max;
            self.base.lut_inv_time_range = if range > 0.0 { 1.0 / range } else { 1.0 };
        } else {
            self.base.lut_min_time = 0.0;
            self.base.lut_max_time = 1.0;
            self.base.lut_inv_time_range = 1.0;
        }
    }

    /// Build an interleaved four-channel LUT at `num_entries` sample points.
    pub fn build_lut(&self, num_entries: i32) -> Vec<f32> {
        let inv_entry_count_factor = if num_entries > 1 {
            1.0 / (num_entries - 1) as f32
        } else {
            0.0
        };
        let mut output = Vec::with_capacity((num_entries * 4).max(0) as usize);
        for index in 0..num_entries {
            let x = self
                .base
                .unnormalize_time(index as f32 * inv_entry_count_factor);
            output.push(self.x_curve.eval(x));
            output.push(self.y_curve.eval(x));
            output.push(self.z_curve.eval(x));
            output.push(self.w_curve.eval(x));
        }
        output
    }

    /// Refresh domain bounds and regenerate the shader LUT.
    pub fn update_lut(&mut self) {
        self.update_time_ranges();
        let x_curve = self.x_curve.clone();
        let y_curve = self.y_curve.clone();
        let z_curve = self.z_curve.clone();
        let w_curve = self.w_curve.clone();
        let min_time = self.base.lut_min_time;
        let inv_range = self.base.lut_inv_time_range;
        self.base.update_lut(|num_entries| {
            let inv_factor = if num_entries > 1 {
                1.0 / (num_entries - 1) as f32
            } else {
                0.0
            };
            let mut out = Vec::with_capacity((num_entries * 4).max(0) as usize);
            for idx in 0..num_entries {
                let x = (idx as f32 * inv_factor / inv_range) + min_time;
                out.push(x_curve.eval(x));
                out.push(y_curve.eval(x));
                out.push(z_curve.eval(x));
                out.push(w_curve.eval(x));
            }
            out
        });
    }

    /// Evaluate the four-channel curve using either the LUT or direct curve keys.
    pub fn sample_curve_internal(&self, x: f32) -> [f32; 4] {
        if !self.base.b_use_lut || self.base.shader_lut.len() < 4 {
            return [
                self.x_curve.eval(x),
                self.y_curve.eval(x),
                self.z_curve.eval(x),
                self.w_curve.eval(x),
            ];
        }
        let max_index = self.base.lut_num_samples_minus_one;
        let remapped = (self.base.normalize_time(x) * max_index).clamp(0.0, max_index);
        let prev_entry = remapped.trunc();
        let next_entry = if prev_entry < max_index {
            prev_entry + 1.0
        } else {
            prev_entry
        };
        let interp = remapped - prev_entry;
        let a_index = (prev_entry * 4.0) as usize;
        let b_index = (next_entry * 4.0) as usize;
        let mut result = [0.0f32; 4];
        for (channel, slot) in result.iter_mut().enumerate() {
            let a = self
                .base
                .shader_lut
                .get(a_index + channel)
                .copied()
                .unwrap_or(0.0);
            let b = self
                .base
                .shader_lut
                .get(b_index + channel)
                .copied()
                .unwrap_or(a);
            *slot = a + (b - a) * interp;
        }
        result
    }

    /// Copy all four component curves and LUT state into `destination`.
    pub fn copy_to(&self, destination: &mut UNiagaraDataInterfaceVector4Curve) {
        destination.base = self.base.clone();
        destination.x_curve = self.x_curve.clone();
        destination.y_curve = self.y_curve.clone();
        destination.z_curve = self.z_curve.clone();
        destination.w_curve = self.w_curve.clone();
        destination.update_lut();
    }

    /// Return whether two Vector4 curve interfaces hold equal curves and LUT flags.
    pub fn equals(&self, other: &UNiagaraDataInterfaceVector4Curve) -> bool {
        self == other
    }

    /// Execute `SampleColorCurve` across all active VectorVM instances.
    pub fn sample_curve(&self, context: &mut FVectorVMExternalFunctionContext) {
        let x_param = context.get_next_register();
        let out_r = context.get_next_register();
        let out_g = context.get_next_register();
        let out_b = context.get_next_register();
        let out_a = context.get_next_register();
        for instance in 0..context.get_num_instances() {
            let sample = self.sample_curve_internal(x_param.get_f32(instance));
            out_r.set_f32(instance, sample[0]);
            out_g.set_f32(instance, sample[1]);
            out_b.set_f32(instance, sample[2]);
            out_a.set_f32(instance, sample[3]);
        }
    }
}
