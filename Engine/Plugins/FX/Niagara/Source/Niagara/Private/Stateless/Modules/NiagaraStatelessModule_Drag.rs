/// Stateless drag force module matching UE `UNiagaraStatelessModule_Drag`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleDrag {
    pub enabled: bool,
    pub drag_min: f32,
    pub drag_max: f32,
}

impl Default for UNiagaraStatelessModuleDrag {
    /// Construct a default drag module with `1.0` default drag.
    fn default() -> Self {
        Self {
            enabled: true,
            drag_min: 1.0,
            drag_max: 1.0,
        }
    }
}

impl UNiagaraStatelessModuleDrag {
    /// Populate `drag_range` matching `UNiagaraStatelessModule_Drag::BuildEmitterData`.
    pub fn build_emitter_data(&self, out_drag_range: &mut [f32; 2]) {
        if !self.enabled {
            return;
        }
        *out_drag_range = [self.drag_min, self.drag_max];
    }
}
