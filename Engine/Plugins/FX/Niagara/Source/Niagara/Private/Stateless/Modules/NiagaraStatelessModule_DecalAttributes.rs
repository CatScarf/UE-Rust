use crate::compiled_data::FNiagaraVariableBase;
use crate::niagara_stateless_common::{
    ENiagaraCoordinateSpace, STATELESS_FEATURE_EXECUTE_CPU, convert_particle_variable_to_stateless,
};
use ue_core::transform::FQuat;

/// Optional owner-scale adjustment for initial decal size (`FNiagaraStatelessSystemScaleBuildData`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FDecalSizeSystemScale {
    pub scale_initial_decal_size: bool,
    pub scale_amount: f32,
}

/// Evaluated decal attribute outputs for one particle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSimulatedDecalAttributes {
    pub orientation: Option<FQuat>,
    pub size: Option<[f32; 3]>,
    pub fade: Option<f32>,
}

/// CPU-only stateless decal attributes module matching UE `UNiagaraStatelessModule_DecalAttributes`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleDecalAttributes {
    pub enabled: bool,
    pub apply_orientation: bool,
    pub apply_size: bool,
    pub apply_fade: bool,
    pub orientation_coordinate_space: ENiagaraCoordinateSpace,
    pub orientation_deg_start: [f32; 3],
    pub orientation_deg_end: [f32; 3],
    pub size_start: [f32; 3],
    pub size_end: [f32; 3],
    pub fade_start: f32,
    pub fade_end: f32,
}

impl Default for UNiagaraStatelessModuleDecalAttributes {
    /// Construct a default decal attributes module with local orientation space.
    fn default() -> Self {
        Self {
            enabled: true,
            apply_orientation: false,
            apply_size: false,
            apply_fade: false,
            orientation_coordinate_space: ENiagaraCoordinateSpace::Local,
            orientation_deg_start: [0.0; 3],
            orientation_deg_end: [0.0; 3],
            size_start: [100.0; 3],
            size_end: [100.0; 3],
            fade_start: 1.0,
            fade_end: 1.0,
        }
    }
}

impl UNiagaraStatelessModuleDecalAttributes {
    /// Return CPU-only feature mask matching `GetFeatureMask`.
    pub fn get_feature_mask() -> u32 {
        STATELESS_FEATURE_EXECUTE_CPU
    }

    /// Collect enabled (or all) stateless decal variables matching `GetOutputVariables`.
    pub fn get_output_variables(&self, include_unused: bool) -> Vec<FNiagaraVariableBase> {
        let specs = [
            (self.apply_orientation, "Particles.DecalOrientation", "Quat"),
            (self.apply_size, "Particles.DecalSize", "Vec3"),
            (self.apply_fade, "Particles.DecalFade", "Float"),
        ];
        specs
            .into_iter()
            .filter(|&(active, _, _)| include_unused || active)
            .map(|(_, full_name, ty)| {
                convert_particle_variable_to_stateless(&FNiagaraVariableBase {
                    name: full_name.to_string(),
                    type_name: ty.to_string(),
                    ..Default::default()
                })
            })
            .collect()
    }

    /// Evaluate per-particle decal orientation, scaled size, and fade matching `ParticleSimulate`.
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
        to_simulation_rotation: FQuat,
        local_to_world_scale: [f32; 3],
        system_scale: Option<FDecalSizeSystemScale>,
    ) -> Vec<FSimulatedDecalAttributes> {
        let mut out = vec![FSimulatedDecalAttributes::default(); normalized_ages.len()];
        if !self.enabled {
            return out;
        }
        let size_scale = match system_scale {
            Some(s) if s.scale_initial_decal_size => [
                1.0 + (local_to_world_scale[0] - 1.0) * s.scale_amount,
                1.0 + (local_to_world_scale[1] - 1.0) * s.scale_amount,
                1.0 + (local_to_world_scale[2] - 1.0) * s.scale_amount,
            ],
            _ => [1.0, 1.0, 1.0],
        };

        for (slot, &age) in out.iter_mut().zip(normalized_ages) {
            let t = age.clamp(0.0, 1.0);
            if self.apply_orientation {
                let rot_deg = [
                    f64::from(
                        self.orientation_deg_start[0]
                            + (self.orientation_deg_end[0] - self.orientation_deg_start[0]) * t,
                    ),
                    f64::from(
                        self.orientation_deg_start[1]
                            + (self.orientation_deg_end[1] - self.orientation_deg_start[1]) * t,
                    ),
                    f64::from(
                        self.orientation_deg_start[2]
                            + (self.orientation_deg_end[2] - self.orientation_deg_start[2]) * t,
                    ),
                ];
                let src_quat = FQuat::from_rotator(rot_deg);
                slot.orientation = Some(to_simulation_rotation.compose(src_quat));
            }
            if self.apply_size {
                slot.size = Some([
                    (self.size_start[0] + (self.size_end[0] - self.size_start[0]) * t)
                        * size_scale[0],
                    (self.size_start[1] + (self.size_end[1] - self.size_start[1]) * t)
                        * size_scale[1],
                    (self.size_start[2] + (self.size_end[2] - self.size_start[2]) * t)
                        * size_scale[2],
                ]);
            }
            if self.apply_fade {
                slot.fade = Some(self.fade_start + (self.fade_end - self.fade_start) * t);
            }
        }
        out
    }
}
