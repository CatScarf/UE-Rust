/// Event script entry owned by a versioned emitter (`FNiagaraEventScriptProperties`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraEventHandlerScriptEntry {
    pub script_id: u64,
    pub is_particle_event_script: bool,
    pub usage_id: [u32; 4],
    pub source_event_name: String,
    pub max_events_per_frame: u32,
}

/// Versioned emitter event handler view inspected by `FNiagaraEventHandlerHandle`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraEventHandlerEmitterView {
    pub emitter_id: u64,
    pub emitter_version: [u32; 4],
    pub event_handlers: Vec<FNiagaraEventHandlerScriptEntry>,
}

/// Stable weak handle to a Niagara particle event handler matching UE `FNiagaraEventHandlerHandle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraEventHandlerHandle {
    pub emitter_id: Option<u64>,
    pub emitter_version: [u32; 4],
    pub usage_id: [u32; 4],
}

impl FNiagaraEventHandlerHandle {
    /// Construct handle if `script` is a particle event script registered on `emitter` (`FNiagaraEventHandlerHandle`).
    pub fn from_script(
        emitter: &FNiagaraEventHandlerEmitterView,
        script: &FNiagaraEventHandlerScriptEntry,
    ) -> Self {
        if !script.is_particle_event_script {
            return Self::default();
        }
        let exists = emitter
            .event_handlers
            .iter()
            .any(|h| h.script_id == script.script_id);
        if !exists {
            return Self::default();
        }
        Self {
            emitter_id: Some(emitter.emitter_id),
            emitter_version: emitter.emitter_version,
            usage_id: script.usage_id,
        }
    }

    /// Resolve event handler properties on `emitter` matching `GetProperties`.
    pub fn get_properties<'a>(
        &self,
        emitter: Option<&'a FNiagaraEventHandlerEmitterView>,
    ) -> Option<&'a FNiagaraEventHandlerScriptEntry> {
        let em = emitter?;
        if self.emitter_id != Some(em.emitter_id) || em.emitter_version != self.emitter_version {
            return None;
        }
        em.event_handlers
            .iter()
            .find(|h| h.is_particle_event_script && h.usage_id == self.usage_id)
    }

    /// Resolve event script ID matching `GetScript`.
    pub fn get_script_id(&self, emitter: Option<&FNiagaraEventHandlerEmitterView>) -> Option<u64> {
        self.get_properties(emitter).map(|p| p.script_id)
    }

    /// Return true when handle resolves to a valid particle event script (`IsValid`).
    pub fn is_valid(&self, emitter: Option<&FNiagaraEventHandlerEmitterView>) -> bool {
        self.get_script_id(emitter).is_some()
    }
}
