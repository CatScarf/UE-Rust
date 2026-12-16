use std::sync::atomic::{AtomicBool, Ordering};

/// Scope of content a validation rule applies to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraValidationScope {
    #[default]
    ProjectContentOnly,
    AllContent,
}

/// Severity of one validation result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraValidationSeverity {
    #[default]
    Info,
    Warning,
    Error,
}

/// Description of an optional validation fix.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraValidationFix {
    pub description: String,
}

/// One validation finding for a Niagara asset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraValidationResult {
    pub severity: ENiagaraValidationSeverity,
    pub summary_text: String,
    pub description: String,
    pub fixes: Vec<FNiagaraValidationFix>,
    pub links: Vec<FNiagaraValidationFix>,
}

/// Validation input context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraValidationContext {
    pub source_package_name: String,
}

static UEFN_MODE: AtomicBool = AtomicBool::new(false);
static CONTENT_SCOPE_ENABLED: AtomicBool = AtomicBool::new(true);

/// Base rule deciding whether and where validation runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraValidationRule {
    pub b_is_config_disabled: bool,
    pub scope: ENiagaraValidationScope,
}

impl UNiagaraValidationRule {
    /// Return whether the rule is enabled.
    pub fn is_enabled(&self) -> bool {
        !self.b_is_config_disabled
    }

    /// Return whether the rule should run for a source package.
    pub fn should_run(&self, source_package_name: &str) -> bool {
        if !self.is_enabled() {
            return false;
        }
        if CONTENT_SCOPE_ENABLED.load(Ordering::Relaxed)
            && self.scope == ENiagaraValidationScope::ProjectContentOnly
            && Self::is_engine_content(source_package_name)
        {
            return false;
        }
        true
    }

    /// Perform validation; the base rule reports no findings.
    pub fn check_validity(&self, _context: &FNiagaraValidationContext) {}

    /// Return whether UEFN mode is enabled.
    pub fn is_uefn_mode() -> bool {
        UEFN_MODE.load(Ordering::Relaxed)
    }

    /// Enable or disable UEFN mode for validation rules.
    pub fn set_uefn_mode(enabled: bool) {
        UEFN_MODE.store(enabled, Ordering::Relaxed);
    }

    /// Enable or disable content-scope filtering.
    pub fn set_content_scope_enabled(enabled: bool) {
        CONTENT_SCOPE_ENABLED.store(enabled, Ordering::Relaxed);
    }

    /// Return whether a package belongs to engine content.
    pub fn is_engine_content(package_name: &str) -> bool {
        if package_name.is_empty() || package_name == "/Engine/Transient" {
            return false;
        }
        package_name.starts_with("/Engine/")
    }
}
