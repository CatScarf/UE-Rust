use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;

/// Shader parameters packed by `UNiagaraStatelessModule_SpriteRotationRate::SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSpriteRotationRateShaderParams {
    pub enabled: bool,
    pub scale: f32,
    pub bias: f32,
}

/// Stateless sprite rotation rate module matching UE `UNiagaraStatelessModule_SpriteRotationRate`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleSpriteRotationRate {
    pub enabled: bool,
    pub rotation_rate_min: f32,
    pub rotation_rate_max: f32,
    pub use_rate_scale: bool,
    pub rate_scale_lut: Vec<f32>,
}

impl Default for UNiagaraStatelessModuleSpriteRotationRate {
    /// Construct a default sprite rotation rate module.
    fn default() -> Self {
        Self {
            enabled: true,
            rotation_rate_min: 0.0,
            rotation_rate_max: 0.0,
            use_rate_scale: false,
            rate_scale_lut: vec![0.0, 1.0],
        }
    }
}

impl UNiagaraStatelessModuleSpriteRotationRate {
    /// Pack shader scale/bias parameters matching `SetShaderParameters`.
    pub fn build_shader_parameters(&self) -> FSpriteRotationRateShaderParams {
        if !self.enabled {
            return FSpriteRotationRateShaderParams::default();
        }
        FSpriteRotationRateShaderParams {
            enabled: true,
            scale: self.rotation_rate_max - self.rotation_rate_min,
            bias: self.rotation_rate_min,
        }
    }

    /// Accumulate `SpriteRotation += Lifetime * RotationRate * RateScale(Age)` (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        lifetimes: &[f32],
        normalized_ages: &[f32],
        previous_normalized_ages: &[f32],
        randoms: &[f32],
        sprite_rotations: &mut [f32],
        previous_sprite_rotations: &mut [f32],
    ) {
        let params = self.build_shader_parameters();
        if !params.enabled {
            return;
        }
        let count = lifetimes
            .len()
            .min(normalized_ages.len())
            .min(previous_normalized_ages.len())
            .min(randoms.len())
            .min(sprite_rotations.len())
            .min(previous_sprite_rotations.len());
        for i in 0..count {
            let rate = params.bias + randoms[i] * params.scale;
            let cur_s = if self.use_rate_scale {
                sample_lut(&self.rate_scale_lut, normalized_ages[i])
            } else {
                normalized_ages[i]
            };
            let prev_s = if self.use_rate_scale {
                sample_lut(&self.rate_scale_lut, previous_normalized_ages[i])
            } else {
                previous_normalized_ages[i]
            };
            sprite_rotations[i] += lifetimes[i] * rate * cur_s;
            previous_sprite_rotations[i] += lifetimes[i] * rate * prev_s;
        }
    }
}
