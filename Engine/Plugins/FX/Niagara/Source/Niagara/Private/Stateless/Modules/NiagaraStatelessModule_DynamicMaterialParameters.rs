/// Number of dynamic material parameter Vec4 registers (`NumParameters`).
pub const DYNAMIC_PARAM_COUNT: usize = 4;
/// Number of scalar channels per Vec4 register (`NumChannelPerParameter`).
pub const DYNAMIC_CHANNELS_PER_PARAM: usize = 4;

/// Linear float range curve for one dynamic material channel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FDynamicChannelCurve {
    pub start: f32,
    pub end: f32,
}

impl FDynamicChannelCurve {
    /// Sample linearly at normalized age `t` in `[0, 1]`.
    pub fn sample(self, t: f32) -> f32 {
        let tc = t.clamp(0.0, 1.0);
        self.start + (self.end - self.start) * tc
    }
}

/// One 4-channel dynamic material parameter set matching `FNiagaraStatelessDynamicParameterSet`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraStatelessDynamicParameterSet {
    pub x_enabled: bool,
    pub y_enabled: bool,
    pub z_enabled: bool,
    pub w_enabled: bool,
    pub channels: [FDynamicChannelCurve; DYNAMIC_CHANNELS_PER_PARAM],
}

impl FNiagaraStatelessDynamicParameterSet {
    /// Return the 4-bit channel enable mask (`GetParameterChannelMask`).
    pub fn channel_mask(&self) -> u32 {
        (u32::from(self.x_enabled))
            | (u32::from(self.y_enabled) << 1)
            | (u32::from(self.z_enabled) << 2)
            | (u32::from(self.w_enabled) << 3)
    }
}

/// Stateless dynamic material parameters module matching UE `UNiagaraStatelessModule_DynamicMaterialParameters`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraStatelessModuleDynamicMaterialParameters {
    pub enabled: bool,
    pub parameter_enabled: [bool; DYNAMIC_PARAM_COUNT],
    pub parameters: [FNiagaraStatelessDynamicParameterSet; DYNAMIC_PARAM_COUNT],
}

impl UNiagaraStatelessModuleDynamicMaterialParameters {
    /// Return canonical Niagara variable name for parameter index `0..4` (`GetParameterVariable`).
    pub fn get_parameter_variable_name(index: usize) -> &'static str {
        match index {
            1 => "DynamicMaterialParameter1",
            2 => "DynamicMaterialParameter2",
            3 => "DynamicMaterialParameter3",
            _ => "DynamicMaterialParameter",
        }
    }

    /// Return the 4-bit enable mask for parameter `index` (`GetParameterChannelMask`).
    pub fn get_parameter_channel_mask(&self, index: usize) -> u32 {
        if index < DYNAMIC_PARAM_COUNT && self.parameter_enabled[index] {
            self.parameters[index].channel_mask()
        } else {
            0
        }
    }

    /// Return packed 16-bit renderer channel mask across all 4 parameter sets (`GetRendererChannelMask`).
    pub fn get_renderer_channel_mask(&self) -> u32 {
        if !self.enabled {
            return 0;
        }
        let mut mask = 0u32;
        for i in 0..DYNAMIC_PARAM_COUNT {
            mask |= self.get_parameter_channel_mask(i) << (i * DYNAMIC_CHANNELS_PER_PARAM);
        }
        mask
    }

    /// Evaluate active dynamic material parameters per particle matching `ParticleSimulate`.
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
    ) -> Vec<[[f32; 4]; DYNAMIC_PARAM_COUNT]> {
        let full_mask = self.get_renderer_channel_mask();
        let mut out = vec![[[0.0f32; 4]; DYNAMIC_PARAM_COUNT]; normalized_ages.len()];
        if full_mask == 0 {
            return out;
        }
        for (i, &age) in normalized_ages.iter().enumerate() {
            for p in 0..DYNAMIC_PARAM_COUNT {
                let pmask = (full_mask >> (p * DYNAMIC_CHANNELS_PER_PARAM)) & 0xF;
                if pmask == 0 {
                    continue;
                }
                let mut val = [0.0f32; 4];
                for c in 0..DYNAMIC_CHANNELS_PER_PARAM {
                    if (pmask & (1 << c)) != 0 {
                        val[c] = self.parameters[p].channels[c].sample(age);
                    }
                }
                out[i][p] = val;
            }
        }
        out
    }
}
