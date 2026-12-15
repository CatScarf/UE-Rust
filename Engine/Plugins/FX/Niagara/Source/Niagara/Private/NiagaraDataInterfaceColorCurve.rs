use crate::vector_vm::FVectorVMExternalFunctionContext;

/// Color curve data interface backed by the cooked shader lookup table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDataInterfaceColorCurve {
    pub lut_min_time: f32,
    pub lut_inv_time_range: f32,
    pub lut_num_samples_minus_one: f32,
    pub shader_lut: Vec<f32>,
}

impl FNiagaraDataInterfaceColorCurve {
    /// Replace the LUT from a flat four-channel sample buffer.
    pub fn set_lut(
        &mut self,
        lut_min_time: f32,
        lut_inv_time_range: f32,
        shader_lut: Vec<f32>,
    ) -> Result<(), String> {
        if shader_lut.is_empty() || !shader_lut.len().is_multiple_of(4) {
            return Err("Color curve LUT must contain four-channel samples".into());
        }
        if !lut_min_time.is_finite() || !lut_inv_time_range.is_finite() || lut_inv_time_range <= 0.0
        {
            return Err("Color curve LUT time range is invalid".into());
        }
        self.lut_num_samples_minus_one = (shader_lut.len() / 4 - 1) as f32;
        self.lut_min_time = lut_min_time;
        self.lut_inv_time_range = lut_inv_time_range;
        self.shader_lut = shader_lut;
        Ok(())
    }

    /// Return the number of LUT samples.
    pub fn num_samples(&self) -> usize {
        self.shader_lut.len() / 4
    }

    /// Sample the color LUT with the clamped four-channel lerp used by the VM.
    pub fn sample_curve(&self, x: f32) -> [f32; 4] {
        if self.shader_lut.len() < 8 {
            return [0.0; 4];
        }
        let max_index = self.lut_num_samples_minus_one;
        let remapped =
            ((x - self.lut_min_time) * self.lut_inv_time_range * max_index).clamp(0.0, max_index);
        let prev = remapped.trunc();
        let next = if prev < max_index { prev + 1.0 } else { prev };
        let interp = remapped - prev;
        let a_index = (prev * 4.0) as usize;
        let b_index = (next * 4.0) as usize;
        let mut result = [0.0f32; 4];
        for (channel, slot) in result.iter_mut().enumerate() {
            let a = self
                .shader_lut
                .get(a_index + channel)
                .copied()
                .unwrap_or(0.0);
            let b = self.shader_lut.get(b_index + channel).copied().unwrap_or(a);
            *slot = a + (b - a) * interp;
        }
        result
    }

    /// Execute SampleColorCurve over the VM external function registers.
    pub fn sample_curve_vm(&self, context: &mut FVectorVMExternalFunctionContext) {
        let x_param = context.get_next_register();
        let red = context.get_next_register();
        let green = context.get_next_register();
        let blue = context.get_next_register();
        let alpha = context.get_next_register();
        for instance in 0..context.get_num_instances() {
            let value = self.sample_curve(x_param.get_f32(instance));
            red.set_f32(instance, value[0]);
            green.set_f32(instance, value[1]);
            blue.set_f32(instance, value[2]);
            alpha.set_f32(instance, value[3]);
        }
    }

    /// Copy the LUT and time range into another color curve interface.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.lut_min_time = self.lut_min_time;
        destination.lut_inv_time_range = self.lut_inv_time_range;
        destination.lut_num_samples_minus_one = self.lut_num_samples_minus_one;
        destination.shader_lut = self.shader_lut.clone();
    }

    /// Return whether two cooked color curve tables are identical.
    pub fn equals(&self, other: &Self) -> bool {
        self.lut_min_time == other.lut_min_time
            && self.lut_inv_time_range == other.lut_inv_time_range
            && self.shader_lut == other.shader_lut
    }
}
