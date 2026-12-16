use crate::compiled_data::FNiagaraVariableBase;

/// Parameter binding scope flags matching `ENiagaraParameterBindingUsage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraParameterBindingUsage {
    #[default]
    User,
    System,
    Emitter,
    Particle,
}

/// Binding constraints gathered for editor pickers matching `FNiagaraParameterBindingConstraints`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterBindingConstraints {
    pub usage: ENiagaraParameterBindingUsage,
    pub allowed_type_definitions: Vec<String>,
    pub allowed_data_interfaces: Vec<String>,
    pub allowed_objects: Vec<String>,
    pub allowed_interfaces: Vec<String>,
}

/// Parameter binding tracking aliased/resolved names and defaults matching UE `FNiagaraParameterBinding`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterBinding {
    pub resolved_parameter: FNiagaraVariableBase,
    pub aliased_parameter: FNiagaraVariableBase,
    pub default_resolved_parameter: FNiagaraVariableBase,
    pub default_aliased_parameter: FNiagaraVariableBase,
    pub binding_usage: ENiagaraParameterBindingUsage,
    pub allowed_type_definitions: Vec<String>,
    pub allowed_data_interfaces: Vec<String>,
    pub allowed_objects: Vec<String>,
    pub allowed_interfaces: Vec<String>,
}

impl FNiagaraParameterBinding {
    /// Update resolved emitter namespaces when an emitter is renamed (`OnRenameEmitter`).
    pub fn on_rename_emitter(&mut self, emitter_name: &str) {
        if is_in_namespace(&self.aliased_parameter.name, "Emitter") {
            self.resolved_parameter = self.aliased_parameter.clone();
            self.resolved_parameter.name =
                replace_root_namespace(&self.resolved_parameter.name, "Emitter", emitter_name);
        }
        if is_in_namespace(&self.default_aliased_parameter.name, "Emitter") {
            self.default_resolved_parameter = self.default_aliased_parameter.clone();
            self.default_resolved_parameter.name = replace_root_namespace(
                &self.default_resolved_parameter.name,
                "Emitter",
                emitter_name,
            );
        }
    }

    /// Rename matching variable binding preserving emitter namespace matching `OnRenameVariable`.
    pub fn on_rename_variable(
        &mut self,
        old_variable: &FNiagaraVariableBase,
        new_variable: &FNiagaraVariableBase,
        emitter_name: &str,
    ) -> bool {
        if self.aliased_parameter.name == old_variable.name
            && self.aliased_parameter.type_name == old_variable.type_name
            && (!is_in_namespace(&self.aliased_parameter.name, "Emitter")
                || is_in_namespace(&self.resolved_parameter.name, emitter_name))
        {
            let prev = self.aliased_parameter.clone();
            self.aliased_parameter = new_variable.clone();
            self.resolved_parameter = self.aliased_parameter.clone();
            self.resolved_parameter.name =
                replace_root_namespace(&self.resolved_parameter.name, "Emitter", emitter_name);
            return self.aliased_parameter != prev;
        }
        false
    }

    /// Reset binding to default when its target variable is removed (`OnRemoveVariable`).
    pub fn on_remove_variable(
        &mut self,
        old_variable: &FNiagaraVariableBase,
        emitter_name: &str,
    ) -> bool {
        if self.aliased_parameter.name == old_variable.name
            && self.aliased_parameter.type_name == old_variable.type_name
            && (!is_in_namespace(&self.aliased_parameter.name, "Emitter")
                || is_in_namespace(&self.resolved_parameter.name, emitter_name))
        {
            let prev = self.aliased_parameter.clone();
            self.aliased_parameter = self.default_aliased_parameter.clone();
            self.resolved_parameter = self.default_resolved_parameter.clone();
            return self.aliased_parameter != prev;
        }
        false
    }

    /// Gather type and class constraints matching `GatherConstraints`.
    pub fn gather_constraints(&self) -> FNiagaraParameterBindingConstraints {
        FNiagaraParameterBindingConstraints {
            usage: self.binding_usage,
            allowed_type_definitions: self.allowed_type_definitions.clone(),
            allowed_data_interfaces: self.allowed_data_interfaces.clone(),
            allowed_objects: self.allowed_objects.clone(),
            allowed_interfaces: self.allowed_interfaces.clone(),
        }
    }

    /// Set the default parameter and reset current binding to it (`SetDefaultParameter`).
    pub fn set_default_parameter(&mut self, variable: FNiagaraVariableBase) {
        self.default_resolved_parameter = variable.clone();
        self.default_aliased_parameter = variable;
        self.set_to_default();
    }

    /// Reset aliased and resolved parameters to defaults (`SetToDefault`).
    pub fn set_to_default(&mut self) {
        self.aliased_parameter = self.default_aliased_parameter.clone();
        self.resolved_parameter = self.default_resolved_parameter.clone();
    }

    /// Return true when aliased parameter matches default (`IsSetToDefault`).
    pub fn is_set_to_default(&self) -> bool {
        self.aliased_parameter == self.default_aliased_parameter
    }

    /// Format binding summary matching `FNiagaraParameterBinding::ToString`.
    pub fn to_binding_string(&self, default_value_bytes: Option<&[u8]>) -> String {
        let mut out = format!(
            "Type({}) Name({})",
            self.resolved_parameter.type_name, self.resolved_parameter.name
        );
        if let Some(bytes) = default_value_bytes {
            out.push_str(" Value(");
            for &b in bytes {
                out.push_str(&format!("{b:02X}"));
            }
            out.push(')');
        }
        out
    }
}

/// Parameter binding carrying an explicit constant byte buffer matching `FNiagaraParameterBindingWithValue`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterBindingWithValue {
    pub binding: FNiagaraParameterBinding,
    pub default_value: Vec<u8>,
    pub expected_struct_size: usize,
}

impl FNiagaraParameterBindingWithValue {
    /// Return a validated view over `default_value` matching `GetConstantValue`.
    pub fn get_constant_value(&self) -> Option<&[u8]> {
        if self.expected_struct_size == 0 || self.default_value.len() != self.expected_struct_size {
            return None;
        }
        Some(&self.default_value)
    }

    /// Overwrite `default_value` when size matches `expected_struct_size` matching `SetConstantValue`.
    pub fn set_constant_value(&mut self, value: &[u8]) -> bool {
        if self.expected_struct_size == 0
            || value.len() != self.expected_struct_size
            || self.default_value.len() != self.expected_struct_size
        {
            return false;
        }
        self.default_value.copy_from_slice(value);
        true
    }
}

/// Parameter binding storing up to 16 bytes inline matching `FNiagaraParameterBindingWithInlineValue`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterBindingWithInlineValue {
    pub binding: FNiagaraParameterBinding,
    pub inline_value: [u8; 16],
    pub value_size: usize,
}

impl FNiagaraParameterBindingWithInlineValue {
    /// Return the active prefix of `inline_value` matching `GetDefaultValueEditorOnly`.
    pub fn get_default_value_bytes(&self) -> &[u8] {
        let n = self.value_size.min(self.inline_value.len());
        &self.inline_value[..n]
    }

    /// Zero-pad and copy `memory` into `inline_value` matching `SetDefaultValueEditorOnly`.
    pub fn set_default_value_bytes(&mut self, memory: &[u8]) -> Result<(), String> {
        if memory.len() > self.inline_value.len() {
            return Err(format!(
                "Inline binding value {} exceeds 16 bytes",
                memory.len()
            ));
        }
        self.inline_value = [0u8; 16];
        self.inline_value[..memory.len()].copy_from_slice(memory);
        self.value_size = memory.len();
        Ok(())
    }
}

/// Return true if `name` starts with `<ns>.`.
fn is_in_namespace(name: &str, ns: &str) -> bool {
    name.strip_prefix(ns)
        .is_some_and(|rest| rest.starts_with('.'))
}

/// Replace leading `<old_ns>.` with `<new_ns>.`.
fn replace_root_namespace(name: &str, old_ns: &str, new_ns: &str) -> String {
    if let Some(rest) = name.strip_prefix(old_ns).and_then(|s| s.strip_prefix('.')) {
        format!("{new_ns}.{rest}")
    } else {
        name.to_string()
    }
}
