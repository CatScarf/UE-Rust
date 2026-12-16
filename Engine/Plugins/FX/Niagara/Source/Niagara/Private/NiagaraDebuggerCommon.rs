/// Filter configuration for Niagara Debug HUD matching UE `FNiagaraDebugHUDSettingsData`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraDebugHudFilterSettingsData {
    pub actor_filter: String,
    pub component_filter: String,
    pub system_filter: String,
    pub effect_type_filter: String,
    pub emitter_filter: String,
}

impl Default for FNiagaraDebugHudFilterSettingsData {
    /// Initialize all debug HUD filters to wildcard `"*"` matching UE constructor.
    fn default() -> Self {
        Self {
            actor_filter: "*".to_string(),
            component_filter: "*".to_string(),
            system_filter: "*".to_string(),
            effect_type_filter: "*".to_string(),
            emitter_filter: "*".to_string(),
        }
    }
}

/// Toggleable variable watch entry matching UE `FNiagaraDebugHUDVariable`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDebugHudVariable {
    pub enabled: bool,
    pub name: String,
}

impl FNiagaraDebugHudVariable {
    /// Join all enabled non-empty variable names with commas (`BuildVariableString`).
    pub fn build_variable_string(variables: &[Self]) -> String {
        let mut output = String::new();
        for var in variables {
            if var.enabled && !var.name.is_empty() {
                if !output.is_empty() {
                    output.push(',');
                }
                output.push_str(&var.name);
            }
        }
        output
    }

    /// Parse comma-separated variable string into enabled variable entries (`InitFromString`).
    pub fn init_from_string(variables_string: &str, out_variables: &mut Vec<Self>) {
        for token in variables_string.split(',') {
            if token.is_empty() {
                continue;
            }
            out_variables.push(Self {
                enabled: true,
                name: token.to_string(),
            });
        }
    }
}
