use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;

/// Shader parameters packed by `UNiagaraStatelessModule_ScaleSpriteSizeBySpeed::SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FScaleSpriteSizeBySpeedShaderParams {
    pub scale_factor_bias: [f32; 2],
    pub scale_factor_scale: [f32; 2],
    pub velocity_norm_inv_sq: f32,
}

/// Stateless speed-driven sprite size module matching UE `UNiagaraStatelessModule_ScaleSpriteSizeBySpeed`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleScaleSpriteSizeBySpeed {
    pub enabled: bool,
    pub velocity_threshold: f32,
    pub min_scale_factor: [f32; 2],
    pub max_scale_factor: [f32; 2],
    pub sample_scale_factor_by_curve: bool,
    pub sample_factor_lut: Vec<f32>,
}

impl Default for UNiagaraStatelessModuleScaleSpriteSizeBySpeed {
    /// Construct a default sprite speed-scale module with identity min/max scale.
    fn default() -> Self {
        Self {
            enabled: true,
            velocity_threshold: 100.0,
            min_scale_factor: [1.0; 2],
            max_scale_factor: [1.0; 2],
            sample_scale_factor_by_curve: false,
            sample_factor_lut: vec![0.0, 1.0],
        }
    }
}

impl UNiagaraStatelessModuleScaleSpriteSizeBySpeed {
    /// Pack shader parameters computing `1 / VelocityThreshold^2` matching `SetShaderParameters`.
    pub fn build_shader_parameters(&self) -> FScaleSpriteSizeBySpeedShaderParams {
        FScaleSpriteSizeBySpeedShaderParams {
            scale_factor_bias: self.min_scale_factor,
            scale_factor_scale: [
                self.max_scale_factor[0] - self.min_scale_factor[0],
                self.max_scale_factor[1] - self.min_scale_factor[1],
            ],
            velocity_norm_inv_sq: if self.velocity_threshold > 0.0 {
                1.0 / (self.velocity_threshold * self.velocity_threshold)
            } else {
                0.0
            },
        }
    }

    /// Multiply `sprite_sizes` and `previous_sprite_sizes` by speed-derived factor (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        positions: &[[f32; 3]],
        previous_positions: Option<&[[f32; 3]]>,
        velocities: Option<&[[f32; 3]]>,
        inv_delta_time: f32,
        sprite_sizes: &mut [[f32; 2]],
        previous_sprite_sizes: &mut [[f32; 2]],
    ) {
        if !self.enabled {
            return;
        }
        let params = self.build_shader_parameters();
        let count = positions
            .len()
            .min(sprite_sizes.len())
            .min(previous_sprite_sizes.len());
        for i in 0..count {
            let vel = if let Some(prev) = previous_positions.and_then(|p| p.get(i)) {
                [
                    (positions[i][0] - prev[0]) * inv_delta_time,
                    (positions[i][1] - prev[1]) * inv_delta_time,
                    (positions[i][2] - prev[2]) * inv_delta_time,
                ]
            } else if let Some(v) = velocities.and_then(|vs| vs.get(i)) {
                *v
            } else {
                [0.0; 3]
            };
            let speed_sq = vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2];
            let norm_speed = (speed_sq * params.velocity_norm_inv_sq).clamp(0.0, 1.0);
            let interp =
                if self.sample_scale_factor_by_curve && self.sample_factor_lut.len() >= 2 {
                    sample_lut(&self.sample_factor_lut, norm_speed)
                } else {
                    norm_speed
                }
                .clamp(0.0, 1.0);

            let factor = [
                params.scale_factor_bias[0] + params.scale_factor_scale[0] * interp,
                params.scale_factor_bias[1] + params.scale_factor_scale[1] * interp,
            ];
            sprite_sizes[i][0] *= factor[0];
            sprite_sizes[i][1] *= factor[1];
            previous_sprite_sizes[i][0] *= factor[0];
            previous_sprite_sizes[i][1] *= factor[1];
        }
    }
}
