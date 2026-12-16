use crate::niagara_data_interface_curve_base::UNiagaraDataInterfaceCurveBase;
use crate::vector_vm::FVectorVMExternalFunctionContext;

/// One key of a simple float curve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FCurveKey {
    pub time: f32,
    pub value: f32,
}

/// Linear-key curve used by vector curve data interfaces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FRichCurve {
    pub keys: Vec<FCurveKey>,
}

impl FRichCurve {
    /// Return the number of curve keys.
    pub fn get_num_keys(&self) -> usize {
        self.keys.len()
    }

    /// Return the first key time, or zero when empty.
    pub fn get_first_key_time(&self) -> f32 {
        self.keys.first().map(|key| key.time).unwrap_or(0.0)
    }

    /// Return the last key time, or zero when empty.
    pub fn get_last_key_time(&self) -> f32 {
        self.keys.last().map(|key| key.time).unwrap_or(0.0)
    }

    /// Evaluate the curve with clamped linear interpolation.
    pub fn eval(&self, time: f32) -> f32 {
        if self.keys.is_empty() {
            return 0.0;
        }
        if time <= self.keys[0].time {
            return self.keys[0].value;
        }
        for pair in self.keys.windows(2) {
            if time <= pair[1].time {
                let span = pair[1].time - pair[0].time;
                if span.abs() <= 1.0e-8 {
                    return pair[1].value;
                }
                let alpha = (time - pair[0].time) / span;
                return pair[0].value + (pair[1].value - pair[0].value) * alpha;
            }
        }
        self.keys.last().map(|key| key.value).unwrap_or(0.0)
    }
}

/// Niagara data interface sampling a three-channel vector curve.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceVectorCurve {
    pub base: UNiagaraDataInterfaceCurveBase,
    pub x_curve: FRichCurve,
    pub y_curve: FRichCurve,
    pub z_curve: FRichCurve,
}

impl Default for UNiagaraDataInterfaceVectorCurve {
    /// Create the default three-channel curve interface.
    fn default() -> Self {
        let mut base = UNiagaraDataInterfaceCurveBase::new(3);
        base.exposed_name = "Vector3 Curve".to_string();
        base.set_default_lut();
        Self {
            base,
            x_curve: FRichCurve::default(),
            y_curve: FRichCurve::default(),
            z_curve: FRichCurve::default(),
        }
    }
}

impl UNiagaraDataInterfaceVectorCurve {
    /// Create an empty vector curve data interface.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update LUT time bounds from all three curve key ranges.
    pub fn update_time_ranges(&mut self) {
        if self.x_curve.get_num_keys() > 0
            || self.y_curve.get_num_keys() > 0
            || self.z_curve.get_num_keys() > 0
        {
            let min_time = [
                self.x_curve.get_num_keys() > 0,
                self.y_curve.get_num_keys() > 0,
                self.z_curve.get_num_keys() > 0,
            ];
            let mut lut_min = f32::MAX;
            for (enabled, curve) in
                min_time
                    .into_iter()
                    .zip([&self.x_curve, &self.y_curve, &self.z_curve])
            {
                if enabled {
                    lut_min = lut_min.min(curve.get_first_key_time());
                }
            }
            let mut lut_max = -f32::MAX;
            for (enabled, curve) in
                min_time
                    .into_iter()
                    .zip([&self.x_curve, &self.y_curve, &self.z_curve])
            {
                if enabled {
                    lut_max = lut_max.max(curve.get_last_key_time());
                }
            }
            self.base.lut_min_time = lut_min;
            self.base.lut_max_time = lut_max;
            self.base.lut_inv_time_range = 1.0 / (lut_max - lut_min);
        } else {
            self.base.lut_min_time = 0.0;
            self.base.lut_max_time = 1.0;
            self.base.lut_inv_time_range = 1.0;
        }
    }

    /// Build an interleaved three-channel LUT at the requested sample count.
    pub fn build_lut(&self, num_entries: i32) -> Vec<f32> {
        let inv_entry_count_factor = if num_entries > 1 {
            1.0 / (num_entries - 1) as f32
        } else {
            0.0
        };
        let mut output = Vec::with_capacity((num_entries * 3).max(0) as usize);
        for index in 0..num_entries {
            let x = self
                .base
                .unnormalize_time(index as f32 * inv_entry_count_factor);
            output.push(self.x_curve.eval(x));
            output.push(self.y_curve.eval(x));
            output.push(self.z_curve.eval(x));
        }
        output
    }

    /// Sample the curve using its LUT, clamping and lerping neighboring entries.
    pub fn sample_curve_internal(&self, x: f32) -> Option<[f32; 3]> {
        if self.base.shader_lut.len() < 3 {
            return None;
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
        let a_index = (prev_entry * 3.0) as usize;
        let b_index = (next_entry * 3.0) as usize;
        let mut result = [0.0f32; 3];
        for (channel, destination) in result.iter_mut().enumerate() {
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
            *destination = a + (b - a) * interp;
        }
        Some(result)
    }

    /// Execute SampleVectorCurve over VM external function registers.
    pub fn sample_curve(&self, context: &mut FVectorVMExternalFunctionContext) {
        let x_param = context.get_next_register();
        let out_x = context.get_next_register();
        let out_y = context.get_next_register();
        let out_z = context.get_next_register();
        for instance in 0..context.get_num_instances() {
            let value = self
                .sample_curve_internal(x_param.get_f32(instance))
                .unwrap_or([0.0; 3]);
            out_x.set_f32(instance, value[0]);
            out_y.set_f32(instance, value[1]);
            out_z.set_f32(instance, value[2]);
        }
    }
}
