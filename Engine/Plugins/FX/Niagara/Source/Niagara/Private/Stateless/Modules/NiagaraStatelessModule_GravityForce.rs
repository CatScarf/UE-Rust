/// Stateless gravity force module matching UE `UNiagaraStatelessModule_GravityForce`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleGravityForce {
    pub enabled: bool,
    pub gravity_min: [f32; 3],
    pub gravity_max: [f32; 3],
}

impl Default for UNiagaraStatelessModuleGravityForce {
    /// Construct a default gravity module matching UE's `-980 cm/s^2` Z gravity.
    fn default() -> Self {
        Self {
            enabled: true,
            gravity_min: [0.0, 0.0, -980.0],
            gravity_max: [0.0, 0.0, -980.0],
        }
    }
}

impl UNiagaraStatelessModuleGravityForce {
    /// Populate gravity range `[min, max]` matching `UNiagaraStatelessModule_GravityForce::BuildEmitterData`.
    pub fn build_emitter_data(
        &self,
        out_gravity_min: &mut [f32; 3],
        out_gravity_max: &mut [f32; 3],
    ) {
        if !self.enabled {
            return;
        }
        *out_gravity_min = self.gravity_min;
        *out_gravity_max = self.gravity_max;
    }
}
