/// Validation scope controlling whether engine assets are skipped (`ENiagaraValidationScope`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraValidationContentScope {
    #[default]
    ProjectContentOnly,
    AllContent,
}

/// Runtime validation rule configuration matching UE `UNiagaraValidationRule`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraValidationRuleImpl {
    pub enabled: bool,
    pub scope: ENiagaraValidationContentScope,
    pub uefn_mode: bool,
    pub content_scope_enabled: bool,
}

impl Default for UNiagaraValidationRuleImpl {
    /// Construct enabled project-content-scoped rule matching UE CVar defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            scope: ENiagaraValidationContentScope::ProjectContentOnly,
            uefn_mode: false,
            content_scope_enabled: true,
        }
    }
}

impl UNiagaraValidationRuleImpl {
    /// Return whether rule should run on `source_package_name` (`ShouldRun`).
    pub fn should_run(&self, source_package_name: &str, engine_plugin_roots: &[&str]) -> bool {
        if !self.enabled {
            return false;
        }
        if self.content_scope_enabled
            && self.scope == ENiagaraValidationContentScope::ProjectContentOnly
            && Self::is_engine_content(source_package_name, engine_plugin_roots)
        {
            return false;
        }
        true
    }

    /// Return true when `package_name` belongs to `/Engine/` or an engine plugin (`IsEngineContent`).
    /// Unset or transient packages return false so validation rules are not silently skipped.
    pub fn is_engine_content(package_name: &str, engine_plugin_roots: &[&str]) -> bool {
        if package_name.is_empty() || package_name == "None" || package_name == "/Engine/Transient"
        {
            return false;
        }
        if package_name == "/Engine" || package_name.starts_with("/Engine/") {
            return true;
        }
        engine_plugin_roots.iter().any(|root| {
            !root.is_empty()
                && (package_name == *root || package_name.starts_with(&format!("{root}/")))
        })
    }

    /// Return current UEFN validation mode flag (`IsUEFNMode`).
    pub fn is_uefn_mode(&self) -> bool {
        self.uefn_mode
    }
}
