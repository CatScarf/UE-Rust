use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;
use ue_core::transform::FQuat;

/// Shader parameters packed by `UNiagaraStatelessModule_MeshRotationRate::SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FMeshRotationRateShaderParams {
    pub module_enabled: bool,
    pub scale_turns: [f32; 3],
    pub bias_turns: [f32; 3],
}

/// Stateless mesh rotation rate module matching UE `UNiagaraStatelessModule_MeshRotationRate`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleMeshRotationRate {
    pub enabled: bool,
    pub rotation_rate_deg_min: [f32; 3],
    pub rotation_rate_deg_max: [f32; 3],
    pub use_rate_scale: bool,
    pub rate_scale_lut: [Vec<f32>; 3],
}

impl Default for UNiagaraStatelessModuleMeshRotationRate {
    /// Construct a default mesh rotation rate module.
    fn default() -> Self {
        Self {
            enabled: true,
            rotation_rate_deg_min: [0.0; 3],
            rotation_rate_deg_max: [0.0; 3],
            use_rate_scale: false,
            rate_scale_lut: [vec![0.0, 1.0], vec![0.0, 1.0], vec![0.0, 1.0]],
        }
    }
}

impl UNiagaraStatelessModuleMeshRotationRate {
    /// Convert deg/s range into turns/s scale & bias matching `BuildEmitterData` + `SetShaderParameters`.
    pub fn build_shader_parameters(&self) -> FMeshRotationRateShaderParams {
        if !self.enabled {
            return FMeshRotationRateShaderParams::default();
        }
        let min_t = [
            self.rotation_rate_deg_min[0] / 360.0,
            self.rotation_rate_deg_min[1] / 360.0,
            self.rotation_rate_deg_min[2] / 360.0,
        ];
        let max_t = [
            self.rotation_rate_deg_max[0] / 360.0,
            self.rotation_rate_deg_max[1] / 360.0,
            self.rotation_rate_deg_max[2] / 360.0,
        ];
        FMeshRotationRateShaderParams {
            module_enabled: true,
            scale_turns: [
                max_t[0] - min_t[0],
                max_t[1] - min_t[1],
                max_t[2] - min_t[2],
            ],
            bias_turns: min_t,
        }
    }

    /// Compose `MeshOrientation *= RotatorToQuat(Lifetime * RotationRate * RateScale(Age))` (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        lifetimes: &[f32],
        normalized_ages: &[f32],
        previous_normalized_ages: &[f32],
        random_triples: &[[f32; 3]],
        orientations: &mut [FQuat],
        previous_orientations: &mut [FQuat],
    ) {
        let params = self.build_shader_parameters();
        if !params.module_enabled {
            return;
        }
        let count = lifetimes
            .len()
            .min(normalized_ages.len())
            .min(previous_normalized_ages.len())
            .min(random_triples.len())
            .min(orientations.len())
            .min(previous_orientations.len());
        for i in 0..count {
            let rate = [
                params.bias_turns[0] + random_triples[i][0] * params.scale_turns[0],
                params.bias_turns[1] + random_triples[i][1] * params.scale_turns[1],
                params.bias_turns[2] + random_triples[i][2] * params.scale_turns[2],
            ];
            let sample_scale = |age: f32| -> [f32; 3] {
                if self.use_rate_scale {
                    [
                        sample_lut(&self.rate_scale_lut[0], age),
                        sample_lut(&self.rate_scale_lut[1], age),
                        sample_lut(&self.rate_scale_lut[2], age),
                    ]
                } else {
                    [age, age, age]
                }
            };
            let cur_s = sample_scale(normalized_ages[i]);
            let prev_s = sample_scale(previous_normalized_ages[i]);
            let life = lifetimes[i];
            let cur_q = FQuat::from_rotator([
                f64::from(life * rate[1] * cur_s[1] * 360.0),
                f64::from(life * rate[2] * cur_s[2] * 360.0),
                f64::from(life * rate[0] * cur_s[0] * 360.0),
            ]);
            let prev_q = FQuat::from_rotator([
                f64::from(life * rate[1] * prev_s[1] * 360.0),
                f64::from(life * rate[2] * prev_s[2] * 360.0),
                f64::from(life * rate[0] * prev_s[0] * 360.0),
            ]);
            orientations[i] = orientations[i].compose(cur_q);
            previous_orientations[i] = previous_orientations[i].compose(prev_q);
        }
    }
}
