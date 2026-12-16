use crate::compiled_data::FNiagaraVariableBase;
use crate::niagara_stateless_common::{
    STATELESS_FEATURE_EXECUTE_CPU, convert_particle_variable_to_stateless,
};

/// Light attribute slot matching `NSMLightAttributesPrivate::EModuleAttribute`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum ELightModuleAttribute {
    Radius = 0,
    Falloff = 1,
    DiffuseScale = 2,
    SpecularScale = 3,
    VolumetricScale = 4,
}

/// Optional owner-scale adjustment for initial light radius (`FNiagaraStatelessSystemScaleBuildData`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FLightRadiusSystemScale {
    pub scale_initial_light_radius: bool,
    pub by_single_axis: bool,
    pub scaling_axis: usize,
    pub scale_amount: f32,
}

/// Evaluated light attribute outputs for one particle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSimulatedLightAttributes {
    pub radius: Option<f32>,
    pub falloff_exponent: Option<f32>,
    pub diffuse_scale: Option<f32>,
    pub specular_scale: Option<f32>,
    pub volumetric_scattering: Option<f32>,
}

/// CPU-only stateless light attributes module matching UE `UNiagaraStatelessModule_LightAttributes`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleLightAttributes {
    pub enabled: bool,
    pub apply_radius: bool,
    pub apply_falloff_exponent: bool,
    pub apply_diffuse_scale: bool,
    pub apply_specular_scale: bool,
    pub apply_volumetric_scattering: bool,
    pub radius: [f32; 2],
    pub falloff_exponent: [f32; 2],
    pub diffuse_scale: [f32; 2],
    pub specular_scale: [f32; 2],
    pub volumetric_scattering: [f32; 2],
}

impl Default for UNiagaraStatelessModuleLightAttributes {
    /// Construct a default light attributes module with all attributes off.
    fn default() -> Self {
        Self {
            enabled: true,
            apply_radius: false,
            apply_falloff_exponent: false,
            apply_diffuse_scale: false,
            apply_specular_scale: false,
            apply_volumetric_scattering: false,
            radius: [100.0, 100.0],
            falloff_exponent: [8.0, 8.0],
            diffuse_scale: [1.0, 1.0],
            specular_scale: [1.0, 1.0],
            volumetric_scattering: [1.0, 1.0],
        }
    }
}

impl UNiagaraStatelessModuleLightAttributes {
    /// Return CPU-only feature mask matching `UNiagaraStatelessModule_LightAttributes::GetFeatureMask`.
    pub fn get_feature_mask() -> u32 {
        STATELESS_FEATURE_EXECUTE_CPU
    }

    /// Collect enabled (or all) stateless light output variables matching `GetOutputVariables`.
    pub fn get_output_variables(&self, include_unused: bool) -> Vec<FNiagaraVariableBase> {
        let specs = [
            (self.apply_radius, "Particles.LightRadius"),
            (self.apply_falloff_exponent, "Particles.LightExponent"),
            (self.apply_diffuse_scale, "Particles.LightDiffuseScale"),
            (self.apply_specular_scale, "Particles.LightSpecularScale"),
            (
                self.apply_volumetric_scattering,
                "Particles.LightVolumetricScattering",
            ),
        ];
        specs
            .into_iter()
            .filter(|&(active, _)| include_unused || active)
            .map(|(_, full_name)| {
                convert_particle_variable_to_stateless(&FNiagaraVariableBase {
                    name: full_name.to_string(),
                    type_name: "Float".to_string(),
                    ..Default::default()
                })
            })
            .collect()
    }

    /// Evaluate per-particle light attributes applying optional owner radius scale (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
        local_to_world_scale: [f32; 3],
        system_scale: Option<FLightRadiusSystemScale>,
    ) -> Vec<FSimulatedLightAttributes> {
        let mut out = vec![FSimulatedLightAttributes::default(); normalized_ages.len()];
        if !self.enabled {
            return out;
        }
        let radius_scale = match system_scale {
            Some(s) if s.scale_initial_light_radius => {
                let axis_scale = if s.by_single_axis {
                    local_to_world_scale[s.scaling_axis.min(2)]
                } else {
                    local_to_world_scale[0]
                        .max(local_to_world_scale[1])
                        .max(local_to_world_scale[2])
                };
                1.0 + (axis_scale - 1.0) * s.scale_amount
            }
            _ => 1.0,
        };

        let sample = |range: [f32; 2], t: f32| range[0] + (range[1] - range[0]) * t.clamp(0.0, 1.0);
        for (slot, &age) in out.iter_mut().zip(normalized_ages) {
            if self.apply_radius {
                slot.radius = Some(sample(self.radius, age) * radius_scale);
            }
            if self.apply_falloff_exponent {
                slot.falloff_exponent = Some(sample(self.falloff_exponent, age));
            }
            if self.apply_diffuse_scale {
                slot.diffuse_scale = Some(sample(self.diffuse_scale, age));
            }
            if self.apply_specular_scale {
                slot.specular_scale = Some(sample(self.specular_scale, age));
            }
            if self.apply_volumetric_scattering {
                slot.volumetric_scattering = Some(sample(self.volumetric_scattering, age));
            }
        }
        out
    }
}
