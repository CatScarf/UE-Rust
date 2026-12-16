use crate::niagara_stateless_module_scale_mesh_size_by_speed::sample_lut;

/// Optional owner-scale override for camera offset (`FNiagaraStatelessSystemScaleBuildData`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FCameraOffsetSystemScale {
    pub scale_camera_offset: bool,
    pub scale_amount: f32,
}

/// Stateless camera offset module matching UE `UNiagaraStatelessModule_CameraOffset`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleCameraOffset {
    pub enabled: bool,
    pub offset_curve: Vec<f32>,
}

impl Default for UNiagaraStatelessModuleCameraOffset {
    /// Construct a default zero camera offset module.
    fn default() -> Self {
        Self {
            enabled: true,
            offset_curve: vec![0.0, 0.0],
        }
    }
}

impl UNiagaraStatelessModuleCameraOffset {
    /// Compute shader scale parameter matching `SetShaderParameters`.
    pub fn compute_camera_offset_scale(
        component_scale: [f32; 3],
        system_scale: Option<FCameraOffsetSystemScale>,
    ) -> f32 {
        match system_scale {
            Some(s) if s.scale_camera_offset => {
                let max_scale = component_scale[0]
                    .max(component_scale[1])
                    .max(component_scale[2]);
                1.0 + (max_scale - 1.0) * s.scale_amount
            }
            _ => 1.0,
        }
    }

    /// Evaluate current and previous camera offsets per particle matching `ParticleSimulate`.
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
        previous_normalized_ages: &[f32],
        camera_offset_scale: f32,
        offsets: &mut [f32],
        previous_offsets: &mut [f32],
    ) {
        if !self.enabled {
            return;
        }
        let count = normalized_ages
            .len()
            .min(previous_normalized_ages.len())
            .min(offsets.len())
            .min(previous_offsets.len());
        for i in 0..count {
            offsets[i] = sample_lut(&self.offset_curve, normalized_ages[i]) * camera_offset_scale;
            previous_offsets[i] =
                sample_lut(&self.offset_curve, previous_normalized_ages[i]) * camera_offset_scale;
        }
    }
}
