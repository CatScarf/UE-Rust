/// Shader parameters packed by `UNiagaraStatelessModule_ScaleMeshSizeBySpeed::SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FScaleMeshSizeBySpeedShaderParams {
    pub scale_factor_bias: [f32; 3],
    pub scale_factor_scale: [f32; 3],
    pub velocity_norm_inv_sq: f32,
}

/// Stateless speed-driven mesh scale module matching UE `UNiagaraStatelessModule_ScaleMeshSizeBySpeed`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleScaleMeshSizeBySpeed {
    pub enabled: bool,
    pub velocity_threshold: f32,
    pub min_scale_factor: [f32; 3],
    pub max_scale_factor: [f32; 3],
    pub sample_scale_factor_by_curve: bool,
    pub sample_factor_lut: Vec<f32>,
}

impl Default for UNiagaraStatelessModuleScaleMeshSizeBySpeed {
    /// Construct a default speed-scale module with identity min/max scale.
    fn default() -> Self {
        Self {
            enabled: true,
            velocity_threshold: 100.0,
            min_scale_factor: [1.0; 3],
            max_scale_factor: [1.0; 3],
            sample_scale_factor_by_curve: false,
            sample_factor_lut: vec![0.0, 1.0],
        }
    }
}

impl UNiagaraStatelessModuleScaleMeshSizeBySpeed {
    /// Pack shader parameters computing `1 / VelocityThreshold^2` matching `SetShaderParameters`.
    pub fn build_shader_parameters(&self) -> FScaleMeshSizeBySpeedShaderParams {
        FScaleMeshSizeBySpeedShaderParams {
            scale_factor_bias: self.min_scale_factor,
            scale_factor_scale: [
                self.max_scale_factor[0] - self.min_scale_factor[0],
                self.max_scale_factor[1] - self.min_scale_factor[1],
                self.max_scale_factor[2] - self.min_scale_factor[2],
            ],
            velocity_norm_inv_sq: if self.velocity_threshold > 0.0 {
                1.0 / (self.velocity_threshold * self.velocity_threshold)
            } else {
                0.0
            },
        }
    }

    /// Multiply particle `scales` and `previous_scales` by speed-derived scale factor (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        positions: &[[f32; 3]],
        previous_positions: Option<&[[f32; 3]]>,
        velocities: Option<&[[f32; 3]]>,
        inv_delta_time: f32,
        scales: &mut [[f32; 3]],
        previous_scales: &mut [[f32; 3]],
    ) {
        if !self.enabled {
            return;
        }
        let params = self.build_shader_parameters();
        let count = positions.len().min(scales.len()).min(previous_scales.len());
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
                params.scale_factor_bias[2] + params.scale_factor_scale[2] * interp,
            ];
            for a in 0..3 {
                scales[i][a] *= factor[a];
                previous_scales[i][a] *= factor[a];
            }
        }
    }
}

/// Linearly interpolate a uniform lookup table over `t` in `[0, 1]`.
pub(crate) fn sample_lut(lut: &[f32], t: f32) -> f32 {
    if lut.is_empty() {
        return t;
    }
    if lut.len() == 1 {
        return lut[0];
    }
    let scaled = t.clamp(0.0, 1.0) * ((lut.len() - 1) as f32);
    let idx0 = (scaled.floor() as usize).min(lut.len() - 1);
    let idx1 = (idx0 + 1).min(lut.len() - 1);
    let frac = scaled - (idx0 as f32);
    lut[idx0] + (lut[idx1] - lut[idx0]) * frac
}
