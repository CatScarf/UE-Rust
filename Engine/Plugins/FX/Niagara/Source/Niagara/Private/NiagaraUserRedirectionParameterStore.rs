use std::collections::BTreeMap;

use crate::compiled_data::FNiagaraVariableBase;

/// Prefix enforced on user namespace parameters matching `FNiagaraConstants::UserNamespace`.
pub const USER_NAMESPACE_PREFIX: &str = "User.";

/// Parameter store maintaining short-name -> `User.*` redirections (`FNiagaraUserRedirectionParameterStore`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraUserRedirectionParameterStore {
    pub parameters: BTreeMap<(String, String), Vec<u8>>,
    pub position_parameters: BTreeMap<String, [f64; 3]>,
    pub user_parameter_redirects: BTreeMap<(String, String), FNiagaraVariableBase>,
}

impl FNiagaraUserRedirectionParameterStore {
    /// Return true if variable name begins with `"User."` matching `IsUserParameter`.
    pub fn is_user_parameter(var: &FNiagaraVariableBase) -> bool {
        var.name.starts_with(USER_NAMESPACE_PREFIX)
    }

    /// Prepend `"User."` onto `var` when not already in the user namespace (`MakeUserVariable`).
    pub fn make_user_variable(var: &mut FNiagaraVariableBase) {
        if !Self::is_user_parameter(var) {
            var.name = format!("{USER_NAMESPACE_PREFIX}{}", var.name);
        }
    }

    /// Strip `"User."` prefix to compute the redirection key (`GetUserRedirection`).
    pub fn get_user_redirection(var: &FNiagaraVariableBase) -> FNiagaraVariableBase {
        if !Self::is_user_parameter(var) {
            return var.clone();
        }
        let mut simple = var.clone();
        simple.name = var
            .name
            .strip_prefix(USER_NAMESPACE_PREFIX)
            .unwrap_or(&var.name)
            .to_string();
        simple
    }

    /// Rebuild `user_parameter_redirects` from stored parameters (`RecreateRedirections`).
    pub fn recreate_redirections(&mut self) {
        self.user_parameter_redirects.clear();
        for (name, type_name) in self.parameters.keys() {
            let var = FNiagaraVariableBase {
                name: name.clone(),
                type_name: type_name.clone(),
                ..Default::default()
            };
            if Self::is_user_parameter(&var) {
                let redir = Self::get_user_redirection(&var);
                self.user_parameter_redirects
                    .insert((redir.name, redir.type_name), var);
            }
        }
    }

    /// Redirect `user_var` to its canonical `User.*` variable if registered (`RedirectUserVariable`).
    pub fn redirect_user_variable(&self, user_var: &mut FNiagaraVariableBase) -> bool {
        let key = (user_var.name.clone(), user_var.type_name.clone());
        if let Some(redirected) = self.user_parameter_redirects.get(&key) {
            *user_var = redirected.clone();
            return true;
        }
        Self::is_user_parameter(user_var)
    }

    /// Add parameter (auto-prefixing `User.`) and record its short-name redirect (`AddParameter`).
    pub fn add_parameter(&mut self, param: &FNiagaraVariableBase, initial_data: Vec<u8>) -> bool {
        let mut add_param = param.clone();
        Self::make_user_variable(&mut add_param);
        let redir = Self::get_user_redirection(&add_param);
        self.user_parameter_redirects
            .insert((redir.name, redir.type_name), add_param.clone());
        let key = (add_param.name, add_param.type_name);
        let inserted = !self.parameters.contains_key(&key);
        self.parameters.entry(key).or_insert(initial_data);
        inserted
    }

    /// Resolve a position parameter name into its canonical storage name (`ResolvePositionStorageName`).
    pub fn resolve_position_storage_name(&self, param_name: &str) -> String {
        let key = (param_name.to_string(), "NiagaraPosition".to_string());
        if let Some(redir) = self.user_parameter_redirects.get(&key) {
            return redir.name.clone();
        }
        if param_name.starts_with(USER_NAMESPACE_PREFIX)
            || self.parameters.contains_key(&key)
            || self.position_parameters.contains_key(param_name)
        {
            return param_name.to_string();
        }
        format!("{USER_NAMESPACE_PREFIX}{param_name}")
    }

    /// Set a position parameter value under its resolved storage name (`SetPositionParameterValue`).
    pub fn set_position_parameter_value(
        &mut self,
        value: [f64; 3],
        param_name: &str,
        add_if_missing: bool,
    ) -> bool {
        let storage_name = self.resolve_position_storage_name(param_name);
        if add_if_missing {
            let var = FNiagaraVariableBase {
                name: storage_name.clone(),
                type_name: "NiagaraPosition".to_string(),
                ..Default::default()
            };
            let redir = Self::get_user_redirection(&var);
            self.user_parameter_redirects
                .insert((redir.name, redir.type_name), var);
            self.position_parameters.insert(storage_name, value);
            true
        } else if let Some(slot) = self.position_parameters.get_mut(&storage_name) {
            *slot = value;
            true
        } else {
            false
        }
    }

    /// Read a position parameter value via resolved storage name (`GetPositionParameterValue`).
    pub fn get_position_parameter_value(&self, param_name: &str) -> Option<[f64; 3]> {
        let storage_name = self.resolve_position_storage_name(param_name);
        self.position_parameters.get(&storage_name).copied()
    }

    /// Remove a parameter and its redirection entry matching `RemoveParameter`.
    pub fn remove_parameter(&mut self, var: &FNiagaraVariableBase) -> bool {
        let mut to_remove = var.clone();
        if var.type_name == "NiagaraPosition" {
            to_remove.name = self.resolve_position_storage_name(&var.name);
            self.position_parameters.remove(&to_remove.name);
        } else if let Some(redir) = self
            .user_parameter_redirects
            .get(&(var.name.clone(), var.type_name.clone()))
        {
            to_remove = redir.clone();
        }
        let redir_key = Self::get_user_redirection(&to_remove);
        self.user_parameter_redirects
            .remove(&(redir_key.name, redir_key.type_name));
        self.parameters
            .remove(&(to_remove.name, to_remove.type_name))
            .is_some()
    }

    /// Convert an existing parameter's type and update its redirect map (`ConvertParameterType`).
    pub fn convert_parameter_type(
        &mut self,
        existing_param: &FNiagaraVariableBase,
        new_type_name: impl Into<String>,
    ) -> bool {
        let new_type = new_type_name.into();
        let old_key = (
            existing_param.name.clone(),
            existing_param.type_name.clone(),
        );
        let Some(bytes) = self.parameters.remove(&old_key) else {
            return false;
        };
        self.parameters
            .insert((existing_param.name.clone(), new_type.clone()), bytes);
        let old_var = Self::get_user_redirection(existing_param);
        if let Some(old_redir) = self
            .user_parameter_redirects
            .remove(&(old_var.name.clone(), old_var.type_name.clone()))
        {
            self.user_parameter_redirects.insert(
                (old_var.name, new_type.clone()),
                FNiagaraVariableBase {
                    name: old_redir.name,
                    type_name: new_type,
                    ..Default::default()
                },
            );
        }
        true
    }

    /// Report any dangling redirect entries without backing parameter data (`SanityCheckData`).
    pub fn sanity_check_dangling_redirects(&self) -> Vec<FNiagaraVariableBase> {
        self.user_parameter_redirects
            .values()
            .filter(|v| {
                !self
                    .parameters
                    .contains_key(&(v.name.clone(), v.type_name.clone()))
                    && !self.position_parameters.contains_key(&v.name)
            })
            .cloned()
            .collect()
    }

    /// Clear all parameters, positions, and redirects (`Empty` / `Reset`).
    pub fn empty(&mut self) {
        self.parameters.clear();
        self.position_parameters.clear();
        self.user_parameter_redirects.clear();
    }
}
