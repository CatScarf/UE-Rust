use crate::niagara_data_interface_curve_base::UNiagaraDataInterfaceCurveBase;
use crate::niagara_data_interface_vector_curve::FRichCurve;

/// Niagara data interface sampling a two-channel vector curve.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceVector2DCurve {
    pub base: UNiagaraDataInterfaceCurveBase,
    pub x_curve: FRichCurve,
    pub y_curve: FRichCurve,
}

impl Default for UNiagaraDataInterfaceVector2DCurve {
    /// Create the default two-channel curve interface.
    fn default() -> Self {
        let mut base = UNiagaraDataInterfaceCurveBase::new(2);
        base.exposed_name = "Vector2D Curve".to_string();
        base.set_default_lut();
        Self {
            base,
            x_curve: FRichCurve::default(),
            y_curve: FRichCurve::default(),
        }
    }
}

impl UNiagaraDataInterfaceVector2DCurve {
    /// Create an empty two-channel curve data interface.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update LUT time bounds from both curve key ranges.
    pub fn update_time_ranges(&mut self) {
        if self.x_curve.get_num_keys() > 0 || self.y_curve.get_num_keys() > 0 {
            let mut lut_min = f32::MAX;
            if self.x_curve.get_num_keys() > 0 {
                lut_min = lut_min.min(self.x_curve.get_first_key_time());
            }
            if self.y_curve.get_num_keys() > 0 {
                lut_min = lut_min.min(self.y_curve.get_first_key_time());
            }
            let mut lut_max = -f32::MAX;
            if self.x_curve.get_num_keys() > 0 {
                lut_max = lut_max.max(self.x_curve.get_last_key_time());
            }
            if self.y_curve.get_num_keys() > 0 {
                lut_max = lut_max.max(self.y_curve.get_last_key_time());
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

    /// Build an interleaved two-channel LUT at the requested sample count.
    pub fn build_lut(&self, num_entries: i32) -> Vec<f32> {
        let inv_entry_count_factor = if num_entries > 1 {
            1.0 / (num_entries - 1) as f32
        } else {
            0.0
        };
        let mut output = Vec::with_capacity((num_entries * 2).max(0) as usize);
        for index in 0..num_entries {
            let x = self
                .base
                .unnormalize_time(index as f32 * inv_entry_count_factor);
            output.push(self.x_curve.eval(x));
            output.push(self.y_curve.eval(x));
        }
        output
    }

    /// Sample the curve using its LUT, clamping and lerping neighboring entries.
    pub fn sample_curve_internal(&self, x: f32) -> Option<[f32; 2]> {
        if self.base.shader_lut.len() < 2 {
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
        let a_index = (prev_entry * 2.0) as usize;
        let b_index = (next_entry * 2.0) as usize;
        let mut result = [0.0f32; 2];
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
}
