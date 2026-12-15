use crate::UNiagaraSystem;
use crate::compiled_data::FNiagaraVariableBase;
use crate::emitter::FVersionedNiagaraEmitterData;

/// Base interface for cached Niagara graph data.
pub trait FNiagaraGraphCachedDataBase {
    /// Collect static variables owned by this cache.
    fn get_static_variables(&self, _out_vars: &mut Vec<FNiagaraVariableBase>) {}

    /// Return whether this cache is valid for a system.
    fn is_valid_for_system(&self, _in_system: &UNiagaraSystem) -> bool {
        false
    }

    /// Record the system that produced this cache.
    fn set_source_system(&mut self, _in_system: &UNiagaraSystem) {}

    /// Return whether this cache is valid for an emitter.
    fn is_valid_for_emitter(&self, _in_emitter_data: &FVersionedNiagaraEmitterData) -> bool {
        false
    }

    /// Record the emitter that produced this cache.
    fn set_source_emitter(&mut self, _in_emitter_data: &FVersionedNiagaraEmitterData) {}
}
