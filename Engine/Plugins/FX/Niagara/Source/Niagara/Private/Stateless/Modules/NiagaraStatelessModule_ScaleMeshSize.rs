use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;

/// Stateless mesh scale module matching UE `UNiagaraStatelessModule_ScaleMeshSize`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleScaleMeshSize {
    pub enabled: bool,
    pub scale_curve_x: Vec<f32>,
    pub scale_curve_y: Vec<f32>,
    pub scale_curve_z: Vec<f32>,
    pub use_scale_curve_range: bool,
    pub curve_scale: [f32; 3],
}

impl Default for UNiagaraStatelessModuleScaleMeshSize {
    /// Construct a default identity mesh size scaling module.
    fn default() -> Self {
        Self {
            enabled: true,
            scale_curve_x: vec![1.0, 1.0],
            scale_curve_y: vec![1.0, 1.0],
            scale_curve_z: vec![1.0, 1.0],
            use_scale_curve_range: false,
            curve_scale: [1.0; 3],
        }
    }
}

impl UNiagaraStatelessModuleScaleMeshSize {
    /// Multiply `scales` and `previous_scales` by curve and scale factor (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
        previous_normalized_ages: &[f32],
        override_curve_scale: Option<[f32; 3]>,
        scales: &mut [[f32; 3]],
        previous_scales: &mut [[f32; 3]],
    ) {
        if !self.enabled {
            return;
        }
        let scale_factor = if self.use_scale_curve_range {
            override_curve_scale.unwrap_or(self.curve_scale)
        } else {
            [1.0; 3]
        };
        let count = normalized_ages
            .len()
            .min(previous_normalized_ages.len())
            .min(scales.len())
            .min(previous_scales.len());
        for i in 0..count {
            let cur = [
                sample_lut(&self.scale_curve_x, normalized_ages[i]),
                sample_lut(&self.scale_curve_y, normalized_ages[i]),
                sample_lut(&self.scale_curve_z, normalized_ages[i]),
            ];
            let prev = [
                sample_lut(&self.scale_curve_x, previous_normalized_ages[i]),
                sample_lut(&self.scale_curve_y, previous_normalized_ages[i]),
                sample_lut(&self.scale_curve_z, previous_normalized_ages[i]),
            ];
            for a in 0..3 {
                scales[i][a] *= cur[a] * scale_factor[a];
                previous_scales[i][a] *= prev[a] * scale_factor[a];
            }
        }
    }
}
