/// Custom version threshold matching `FNiagaraCustomVersion::EmitterStateAddLoopDelayEnabled`.
pub const NIAGARA_CV_EMITTER_STATE_ADD_LOOP_DELAY_ENABLED: i32 = 100;

/// Stateless/system emitter loop delay range evaluated during `PostSerialize`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FEmitterStateLoopDelayRange {
    pub min: f32,
    pub max: f32,
    pub parameter_offset: i32,
}

/// Emitter lifecycle state configuration matching UE `FNiagaraEmitterStateData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraEmitterStateData {
    pub loop_delay: FEmitterStateLoopDelayRange,
    pub loop_delay_enabled: bool,
}

impl Default for FNiagaraEmitterStateData {
    /// Construct emitter state with unbound zero loop delay and `loop_delay_enabled = false`.
    fn default() -> Self {
        Self {
            loop_delay: FEmitterStateLoopDelayRange {
                min: 0.0,
                max: 0.0,
                parameter_offset: -1,
            },
            loop_delay_enabled: false,
        }
    }
}

impl FNiagaraEmitterStateData {
    /// Upgrade legacy serialized state enabling `loop_delay_enabled` when delay is bound or non-zero (`PostSerialize`).
    pub fn post_serialize(&mut self, is_loading: bool, custom_version: i32) {
        if is_loading && custom_version < NIAGARA_CV_EMITTER_STATE_ADD_LOOP_DELAY_ENABLED {
            let eps = 1.0e-4f32;
            if self.loop_delay.parameter_offset != -1
                || self.loop_delay.min.abs() > eps
                || self.loop_delay.max.abs() > eps
            {
                self.loop_delay_enabled = true;
            }
        }
    }
}
