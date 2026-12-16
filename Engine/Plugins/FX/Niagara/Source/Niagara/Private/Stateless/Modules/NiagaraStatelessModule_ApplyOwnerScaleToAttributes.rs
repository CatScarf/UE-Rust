use crate::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;

/// Shared name used when allocating owner scale data in `FNiagaraStatelessEmitterDataBuildContext`.
pub const SYSTEM_SCALE_SHARED_DATA_NAME: &str = "FNiagaraStatelessSystemScaleBuildData";

/// Owner scale configuration matching UE `FNiagaraStatelessSystemScaleBuildData`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraStatelessSystemScaleBuildData {
    pub scale_camera_offset: bool,
    pub scale_camera_offset_amount: f32,
    pub scale_forces: bool,
    pub scale_forces_amount: f32,
    pub scale_initial_velocity: bool,
    pub scale_initial_velocity_amount: f32,
    pub scale_initial_ribbon_width: bool,
    pub scale_initial_ribbon_width_amount: f32,
    pub scale_initial_sprite_size: bool,
    pub scale_initial_sprite_size_amount: f32,
    pub scale_initial_decal_size: bool,
    pub scale_initial_decal_size_amount: f32,
    pub scale_initial_light_radius: bool,
    pub scale_initial_light_radius_by_single_axis: bool,
    pub scale_initial_light_radius_scaling_axis: usize,
    pub scale_initial_light_radius_scale_amount: f32,
}

impl FNiagaraStatelessSystemScaleBuildData {
    /// Return true if any of the 7 supported owner-scale flags are active (`bAnyEnabled`).
    pub fn any_enabled(&self) -> bool {
        self.scale_camera_offset
            || self.scale_forces
            || self.scale_initial_velocity
            || self.scale_initial_ribbon_width
            || self.scale_initial_sprite_size
            || self.scale_initial_decal_size
            || self.scale_initial_light_radius
    }
}

/// Stateless owner-scale module matching UE `UNiagaraStatelessModule_ApplyOwnerScaleToAttributes`.
#[derive(Clone, Copy, Debug, Default)]
pub struct UNiagaraStatelessModuleApplyOwnerScaleToAttributes {
    pub enabled: bool,
    pub system_scale_data: FNiagaraStatelessSystemScaleBuildData,
}

impl UNiagaraStatelessModuleApplyOwnerScaleToAttributes {
    /// Allocate shared built data when enabled and at least one scale flag is set (`BuildEmitterData`).
    pub fn build_emitter_data(
        &self,
        build_context: &mut FNiagaraStatelessEmitterDataBuildContext,
    ) -> Result<Option<usize>, String> {
        if !self.enabled || !self.system_scale_data.any_enabled() {
            return Ok(None);
        }
        let offset =
            build_context.allocate_shared_built_data(SYSTEM_SCALE_SHARED_DATA_NAME, 64, 16)?;
        Ok(Some(offset))
    }
}
