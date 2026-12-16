use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;

/// Stateless ribbon width scaling module matching UE `UNiagaraStatelessModule_ScaleRibbonWidth`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleScaleRibbonWidth {
    pub enabled: bool,
    pub scale_curve: Vec<f32>,
    pub use_scale_curve_range: bool,
    pub curve_scale: f32,
}

impl Default for UNiagaraStatelessModuleScaleRibbonWidth {
    /// Construct a default identity ribbon width scaling module.
    fn default() -> Self {
        Self {
            enabled: true,
            scale_curve: vec![1.0, 1.0],
            use_scale_curve_range: false,
            curve_scale: 1.0,
        }
    }
}

impl UNiagaraStatelessModuleScaleRibbonWidth {
    /// Multiply `ribbon_widths` and `previous_ribbon_widths` by curve and scale factor (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
        previous_normalized_ages: &[f32],
        override_curve_scale: Option<f32>,
        ribbon_widths: &mut [f32],
        previous_ribbon_widths: &mut [f32],
    ) {
        if !self.enabled {
            return;
        }
        let scale_factor = if self.use_scale_curve_range {
            override_curve_scale.unwrap_or(self.curve_scale)
        } else {
            1.0
        };
        let count = normalized_ages
            .len()
            .min(previous_normalized_ages.len())
            .min(ribbon_widths.len())
            .min(previous_ribbon_widths.len());
        for i in 0..count {
            let cur_s = sample_lut(&self.scale_curve, normalized_ages[i]);
            let prev_s = sample_lut(&self.scale_curve, previous_normalized_ages[i]);
            ribbon_widths[i] *= scale_factor * cur_s;
            previous_ribbon_widths[i] *= scale_factor * prev_s;
        }
    }
}
