/// Emitter target selection mode matching UE `ENiagaraDataInterfaceEmitterBindingMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDataInterfaceEmitterBindingMode {
    #[default]
    SelfEmitter,
    Other,
}

/// Emitter handle metadata scanned by `FNiagaraDataInterfaceEmitterBinding`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FEmitterBindingCandidate {
    pub emitter_id: u64,
    pub unique_emitter_name: String,
    pub is_enabled: bool,
}

/// Resolved DI metadata from system or particle scripts used for `Self` binding lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FResolvedDISourceEmitter {
    pub data_interface_id: u64,
    pub compile_name: String,
    pub resolved_source_emitter_name: String,
    pub owner_emitter_id: Option<u64>,
}

/// Data interface emitter target binding matching UE `FNiagaraDataInterfaceEmitterBinding`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataInterfaceEmitterBinding {
    pub binding_mode: ENiagaraDataInterfaceEmitterBindingMode,
    pub emitter_name: String,
}

impl FNiagaraDataInterfaceEmitterBinding {
    /// Resolve target emitter candidate matching `FNiagaraDataInterfaceEmitterBinding::Resolve`.
    pub fn resolve<'a>(
        &self,
        data_interface_id: u64,
        direct_outer_emitter_id: Option<u64>,
        candidates: &'a [FEmitterBindingCandidate],
        system_script_resolved_dis: &[FResolvedDISourceEmitter],
    ) -> Option<&'a FEmitterBindingCandidate> {
        match self.binding_mode {
            ENiagaraDataInterfaceEmitterBindingMode::SelfEmitter => {
                if let Some(outer_id) = direct_outer_emitter_id {
                    return candidates.iter().find(|c| c.emitter_id == outer_id);
                }
                let src_name = system_script_resolved_dis
                    .iter()
                    .find(|d| d.data_interface_id == data_interface_id)
                    .map(|d| d.resolved_source_emitter_name.as_str())
                    .filter(|s| !s.is_empty())?;
                candidates
                    .iter()
                    .find(|c| c.unique_emitter_name == src_name)
            }
            ENiagaraDataInterfaceEmitterBindingMode::Other => {
                if self.emitter_name.is_empty() {
                    return None;
                }
                candidates.iter().find(|c| {
                    c.unique_emitter_name
                        .eq_ignore_ascii_case(&self.emitter_name)
                })
            }
        }
    }

    /// Resolve handle directly when owning emitter handle is known (`ResolveHandle(System, OwnerEmitter)`).
    pub fn resolve_with_owner<'a>(
        &self,
        candidates: &'a [FEmitterBindingCandidate],
        owner_emitter: Option<&'a FEmitterBindingCandidate>,
    ) -> Option<&'a FEmitterBindingCandidate> {
        match self.binding_mode {
            ENiagaraDataInterfaceEmitterBindingMode::SelfEmitter => owner_emitter,
            ENiagaraDataInterfaceEmitterBindingMode::Other => {
                if self.emitter_name.is_empty() {
                    return None;
                }
                candidates.iter().find(|c| {
                    c.unique_emitter_name
                        .eq_ignore_ascii_case(&self.emitter_name)
                })
            }
        }
    }

    /// Resolve unique emitter display name with `"Self"` / `emitter_name` fallback (`ResolveUniqueName`).
    pub fn resolve_unique_name(
        &self,
        data_interface_id: u64,
        direct_outer_emitter_id: Option<u64>,
        candidates: &[FEmitterBindingCandidate],
        system_script_resolved_dis: &[FResolvedDISourceEmitter],
    ) -> String {
        if let Some(found) = self.resolve(
            data_interface_id,
            direct_outer_emitter_id,
            candidates,
            system_script_resolved_dis,
        ) {
            return found.unique_emitter_name.clone();
        }
        match self.binding_mode {
            ENiagaraDataInterfaceEmitterBindingMode::SelfEmitter => "Self".to_string(),
            ENiagaraDataInterfaceEmitterBindingMode::Other => self.emitter_name.clone(),
        }
    }
}
