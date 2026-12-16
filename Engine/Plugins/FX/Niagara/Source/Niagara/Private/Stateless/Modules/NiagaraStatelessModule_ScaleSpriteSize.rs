use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;

/// Stateless sprite size scaling module matching UE `UNiagaraStatelessModule_ScaleSpriteSize`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleScaleSpriteSize {
    pub enabled: bool,
    pub scale_curve_x: Vec<f32>,
    pub scale_curve_y: Vec<f32>,
    pub use_scale_curve_range: bool,
    pub curve_scale: [f32; 2],
}

impl Default for UNiagaraStatelessModuleScaleSpriteSize {
    /// Construct a default identity sprite size scaling module.
    fn default() -> Self {
        Self {
            enabled: true,
            scale_curve_x: vec![1.0, 1.0],
            scale_curve_y: vec![1.0, 1.0],
            use_scale_curve_range: false,
            curve_scale: [1.0, 1.0],
        }
    }
}

impl UNiagaraStatelessModuleScaleSpriteSize {
    /// Multiply `sprite_sizes` and `previous_sprite_sizes` by curve and scale factor (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
        previous_normalized_ages: &[f32],
        override_curve_scale: Option<[f32; 2]>,
        sprite_sizes: &mut [[f32; 2]],
        previous_sprite_sizes: &mut [[f32; 2]],
    ) {
        if !self.enabled {
            return;
        }
        let scale_factor = if self.use_scale_curve_range {
            override_curve_scale.unwrap_or(self.curve_scale)
        } else {
            [1.0, 1.0]
        };
        let count = normalized_ages
            .len()
            .min(previous_normalized_ages.len())
            .min(sprite_sizes.len())
            .min(previous_sprite_sizes.len());
        for i in 0..count {
            let cur_x = sample_lut(&self.scale_curve_x, normalized_ages[i]);
            let cur_y = sample_lut(&self.scale_curve_y, normalized_ages[i]);
            let prev_x = sample_lut(&self.scale_curve_x, previous_normalized_ages[i]);
            let prev_y = sample_lut(&self.scale_curve_y, previous_normalized_ages[i]);

            sprite_sizes[i][0] *= scale_factor[0] * cur_x;
            sprite_sizes[i][1] *= scale_factor[1] * cur_y;
            previous_sprite_sizes[i][0] *= scale_factor[0] * prev_x;
            previous_sprite_sizes[i][1] *= scale_factor[1] * prev_y;
        }
    }
}
