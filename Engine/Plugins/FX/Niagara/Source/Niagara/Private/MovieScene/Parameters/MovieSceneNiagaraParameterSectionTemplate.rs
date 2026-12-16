use std::collections::BTreeMap;

use crate::compiled_data::FNiagaraVariableBase;

/// Target parameter override store representing a `UNiagaraComponent` override table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FMovieSceneNiagaraComponentTarget {
    pub component_id: u64,
    pub override_parameters: BTreeMap<(String, String), Vec<u8>>,
    pub asset_exposed_parameters: BTreeMap<(String, String), Vec<u8>>,
}

impl FMovieSceneNiagaraComponentTarget {
    /// Look up raw bytes in component overrides first, then asset exposed parameters.
    pub fn find_parameter_data(&self, param: &FNiagaraVariableBase) -> Option<&[u8]> {
        let key = (param.name.clone(), param.type_name.clone());
        self.override_parameters
            .get(&key)
            .or_else(|| self.asset_exposed_parameters.get(&key))
            .map(Vec::as_slice)
    }

    /// Set override parameter bytes matching `SetParameterData`.
    pub fn set_override_parameter(&mut self, param: &FNiagaraVariableBase, data: Vec<u8>) {
        self.override_parameters
            .insert((param.name.clone(), param.type_name.clone()), data);
    }

    /// Remove an override parameter matching `RemoveParameter`.
    pub fn remove_override_parameter(&mut self, param: &FNiagaraVariableBase) {
        self.override_parameters
            .remove(&(param.name.clone(), param.type_name.clone()));
    }
}

/// Cached per-component target binding built in `Initialize` (`FComponentData`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FMovieSceneNiagaraComponentData {
    pub component_id: u64,
    pub target_parameter: FNiagaraVariableBase,
    pub current_value: Option<Vec<u8>>,
}

/// Pre-animated state token matching `FPreAnimatedParameterValueToken`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FPreAnimatedParameterValueToken {
    pub component_id: u64,
    pub parameter: FNiagaraVariableBase,
    pub previous_value_data: Option<Vec<u8>>,
}

impl FPreAnimatedParameterValueToken {
    /// Capture existing override state on a component matching `CacheExistingState`.
    pub fn cache_existing_state(
        component: &FMovieSceneNiagaraComponentTarget,
        parameter: FNiagaraVariableBase,
    ) -> Self {
        let key = (parameter.name.clone(), parameter.type_name.clone());
        let previous = component.override_parameters.get(&key).cloned();
        Self {
            component_id: component.component_id,
            parameter,
            previous_value_data: previous,
        }
    }

    /// Restore pre-animated state onto a component matching `RestoreState`.
    pub fn restore_state(&self, component: &mut FMovieSceneNiagaraComponentTarget) {
        match &self.previous_value_data {
            None => component.remove_override_parameter(&self.parameter),
            Some(bytes) => component.set_override_parameter(&self.parameter, bytes.clone()),
        }
    }
}

/// Execution token emitted by `Evaluate` matching `FSetParameterValueExecutionToken`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FSetParameterValueExecutionToken {
    pub component_id: u64,
    pub parameter: FNiagaraVariableBase,
    pub data: Vec<u8>,
}

impl FSetParameterValueExecutionToken {
    /// Apply token to a component, returning its saved pre-animated restore token (`Execute`).
    pub fn execute(
        &self,
        component: &mut FMovieSceneNiagaraComponentTarget,
    ) -> FPreAnimatedParameterValueToken {
        let saved = FPreAnimatedParameterValueToken::cache_existing_state(
            component,
            self.parameter.clone(),
        );
        component.set_override_parameter(&self.parameter, self.data.clone());
        saved
    }
}

/// Sequencer evaluation template matching `FMovieSceneNiagaraParameterSectionTemplate`.
#[derive(Clone, Debug, Default)]
pub struct FMovieSceneNiagaraParameterSectionTemplate {
    pub parameter: FNiagaraVariableBase,
    pub alternate_parameter_types: Vec<String>,
    pub cached_component_data: Vec<FMovieSceneNiagaraComponentData>,
}

impl FMovieSceneNiagaraParameterSectionTemplate {
    /// Create a parameter section template targeting `parameter`.
    pub fn new(parameter: FNiagaraVariableBase, alternate_parameter_types: Vec<String>) -> Self {
        Self {
            parameter,
            alternate_parameter_types,
            cached_component_data: Vec::new(),
        }
    }

    /// Resolve matching or alternate-type parameters across bound components (`Initialize`).
    pub fn initialize(&mut self, bound_components: &[FMovieSceneNiagaraComponentTarget]) {
        self.cached_component_data.clear();
        for comp in bound_components {
            let mut target_param: Option<FNiagaraVariableBase> = None;
            let mut param_data = comp.find_parameter_data(&self.parameter);
            if param_data.is_some() {
                target_param = Some(self.parameter.clone());
            } else {
                for alt_type in &self.alternate_parameter_types {
                    let alt_var = FNiagaraVariableBase {
                        name: self.parameter.name.clone(),
                        type_name: alt_type.clone(),
                        layout_info: self.parameter.layout_info,
                    };
                    if let Some(found) = comp.find_parameter_data(&alt_var) {
                        param_data = Some(found);
                        target_param = Some(alt_var);
                        break;
                    }
                }
            }
            if let (Some(target), Some(bytes)) = (target_param, param_data) {
                self.cached_component_data
                    .push(FMovieSceneNiagaraComponentData {
                        component_id: comp.component_id,
                        target_parameter: target,
                        current_value: Some(bytes.to_vec()),
                    });
            }
        }
    }

    /// Emit execution tokens using `evaluate_fn` matching `Evaluate`.
    pub fn evaluate<F>(
        &self,
        eval_time_seconds: f64,
        mut evaluate_fn: F,
    ) -> Vec<FSetParameterValueExecutionToken>
    where
        F: FnMut(f64, &FNiagaraVariableBase, &[u8]) -> Vec<u8>,
    {
        let mut tokens = Vec::new();
        for comp_data in &self.cached_component_data {
            if let Some(ref current_bytes) = comp_data.current_value {
                let animated = evaluate_fn(
                    eval_time_seconds,
                    &comp_data.target_parameter,
                    current_bytes,
                );
                tokens.push(FSetParameterValueExecutionToken {
                    component_id: comp_data.component_id,
                    parameter: comp_data.target_parameter.clone(),
                    data: animated,
                });
            }
        }
        tokens
    }
}
