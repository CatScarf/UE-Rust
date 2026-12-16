use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;

/// Stateless color scaling module matching UE `UNiagaraStatelessModule_ScaleColor`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleScaleColor {
    pub enabled: bool,
    pub channel_luts: [Vec<f32>; 4],
}

impl Default for UNiagaraStatelessModuleScaleColor {
    /// Construct a default white-pass color scaling module.
    fn default() -> Self {
        Self {
            enabled: true,
            channel_luts: [
                vec![1.0, 1.0],
                vec![1.0, 1.0],
                vec![1.0, 1.0],
                vec![1.0, 1.0],
            ],
        }
    }
}

impl UNiagaraStatelessModuleScaleColor {
    /// Multiply per-particle RGBA colors by sampled curve values (`ParticleSimulate`).
    pub fn simulate_particles(&self, normalized_ages: &[f32], colors: &mut [[f32; 4]]) {
        if !self.enabled {
            return;
        }
        for (color, &age) in colors.iter_mut().zip(normalized_ages) {
            for (c, lut) in color.iter_mut().zip(&self.channel_luts) {
                *c *= sample_lut(lut, age);
            }
        }
    }
}
