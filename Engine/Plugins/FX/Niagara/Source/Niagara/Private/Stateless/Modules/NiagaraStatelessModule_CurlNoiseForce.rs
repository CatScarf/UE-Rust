/// Transient curl noise force build fields populated into `FPhysicsBuildData`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FStatelessCurlNoiseBuildData {
    pub noise_enabled: bool,
    pub noise_strength: f32,
    pub noise_frequency: f32,
    pub noise_field_offset_min: [f32; 3],
    pub noise_field_offset_max: [f32; 3],
}

/// Stateless curl noise force module matching UE `UNiagaraStatelessModule_CurlNoiseForce`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleCurlNoiseForce {
    pub enabled: bool,
    pub noise_strength: f32,
    pub noise_frequency: f32,
    pub bias_noise_field_enabled: bool,
    pub bias_noise_field_min: [f32; 3],
    pub bias_noise_field_max: [f32; 3],
}

impl Default for UNiagaraStatelessModuleCurlNoiseForce {
    /// Construct a default curl noise module matching UE defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            noise_strength: 100.0,
            noise_frequency: 1.0,
            bias_noise_field_enabled: false,
            bias_noise_field_min: [0.0; 3],
            bias_noise_field_max: [0.0; 3],
        }
    }
}

impl UNiagaraStatelessModuleCurlNoiseForce {
    /// Populate curl noise fields matching `UNiagaraStatelessModule_CurlNoiseForce::BuildEmitterData`.
    pub fn build_emitter_data(&self, out: &mut FStatelessCurlNoiseBuildData) {
        if !self.enabled {
            return;
        }
        out.noise_enabled = true;
        out.noise_strength = self.noise_strength;
        out.noise_frequency = self.noise_frequency;
        if self.bias_noise_field_enabled {
            out.noise_field_offset_min = self.bias_noise_field_min;
            out.noise_field_offset_max = self.bias_noise_field_max;
        } else {
            out.noise_field_offset_min = [0.0; 3];
            out.noise_field_offset_max = [0.0; 3];
        }
    }
}
