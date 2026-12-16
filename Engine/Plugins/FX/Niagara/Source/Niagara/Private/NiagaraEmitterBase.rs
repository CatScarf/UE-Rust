use crate::compiled_data::FNiagaraVariableBase;

/// Versioned reference to an emitter base matching `FVersionedNiagaraEmitterBase`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FVersionedNiagaraEmitterBase {
    pub emitter_id: Option<u64>,
    pub version: [u32; 4],
}

impl FVersionedNiagaraEmitterBase {
    /// Resolve a weak versioned reference; clears `version` if target emitter is absent.
    pub fn from_weak(weak: FVersionedNiagaraEmitterBaseWeakPtr, alive: bool) -> Self {
        if alive && weak.emitter_id.is_some() {
            Self {
                emitter_id: weak.emitter_id,
                version: weak.version,
            }
        } else {
            Self {
                emitter_id: None,
                version: [0; 4],
            }
        }
    }

    /// Convert to weak versioned emitter reference matching `ToWeakPtr`.
    pub fn to_weak_ptr(&self) -> FVersionedNiagaraEmitterBaseWeakPtr {
        FVersionedNiagaraEmitterBaseWeakPtr {
            emitter_id: self.emitter_id,
            version: self.version,
        }
    }
}

/// Weak versioned emitter reference matching `FVersionedNiagaraEmitterBaseWeakPtr`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FVersionedNiagaraEmitterBaseWeakPtr {
    pub emitter_id: Option<u64>,
    pub version: [u32; 4],
}

/// System-side attribute/user-variable lookup host for `UNiagaraEmitterBase`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSystemAttributeQueryHost {
    pub needs_post_load: bool,
    pub system_attributes: Vec<(String, String)>,
    pub user_variables: Vec<String>,
}

/// Shared base class for stateful and stateless emitters matching UE `UNiagaraEmitterBase`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraEmitterBase {
    pub unique_emitter_name: String,
    pub object_name: String,
    pub is_asset: bool,
    pub needs_post_load: bool,
    pub name_change_history: Vec<(String, String)>,
}

impl UNiagaraEmitterBase {
    /// Return unique emitter name matching `GetUniqueEmitterName`.
    pub fn get_unique_emitter_name(&self) -> &str {
        &self.unique_emitter_name
    }

    /// Update unique emitter name, sync underlying object name, and record rename event (`SetUniqueEmitterName`).
    pub fn set_unique_emitter_name(&mut self, new_name: impl Into<String>) -> bool {
        let new_name = new_name.into();
        if new_name == self.unique_emitter_name {
            return false;
        }
        let old_name = std::mem::replace(&mut self.unique_emitter_name, new_name.clone());
        let existing_plain = if self.is_asset {
            self.object_name
                .trim_end_matches(|c: char| c.is_ascii_digit() || c == '_')
                .to_string()
        } else {
            self.object_name.clone()
        };
        if existing_plain != new_name {
            self.object_name = new_name.clone();
        }
        self.name_change_history.push((old_name, new_name));
        true
    }

    /// Check whether owning system can provide `variable` and return bound type (`CanObtainSystemAttribute`).
    pub fn can_obtain_system_attribute(
        &self,
        system: Option<&FNiagaraSystemAttributeQueryHost>,
        variable: &FNiagaraVariableBase,
    ) -> Option<String> {
        if self.needs_post_load {
            return None;
        }
        let sys = system?;
        if sys.needs_post_load {
            return None;
        }
        sys.system_attributes
            .iter()
            .find(|(name, _)| name == &variable.name)
            .map(|(_, ty)| ty.clone())
    }

    /// Check whether owning system exposes `variable` as a user parameter (`CanObtainUserVariable`).
    pub fn can_obtain_user_variable(
        &self,
        system: Option<&FNiagaraSystemAttributeQueryHost>,
        variable: &FNiagaraVariableBase,
    ) -> bool {
        if self.needs_post_load {
            return false;
        }
        let Some(sys) = system else {
            return false;
        };
        if sys.needs_post_load {
            return false;
        }
        sys.user_variables.iter().any(|name| name == &variable.name)
    }
}
