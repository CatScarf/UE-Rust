/// Log category tag passed to UE::RigVM script error helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FScriptErrorLogCategory {
    pub name: String,
}

impl FScriptErrorLogCategory {
    /// Construct a named log category.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// Dispatch channel selected by RaiseScriptErrorOrLog / RaiseScriptWarningOrLog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EScriptErrorDispatch {
    ScriptError,
    ScriptWarning,
    LogError,
    LogWarning,
}

/// Captured script or log diagnostic emitted by RigVM error helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FScriptErrorRecord {
    pub dispatch: EScriptErrorDispatch,
    pub category: String,
    pub message: String,
}

/// Thread-scoped script frame and diagnostic sink matching UE::RigVM::Private behavior.
#[derive(Debug, Default, Clone)]
pub struct FScriptErrorSink {
    pub active_script_frame: bool,
    pub shipping_without_editor: bool,
    pub records: Vec<FScriptErrorRecord>,
}

impl FScriptErrorSink {
    /// Create a default script error sink with no active script frame.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return true when a script frame is active and script error raising is enabled in this build.
    pub fn can_raise_script_error(&self) -> bool {
        !self.shipping_without_editor && self.active_script_frame
    }

    /// Raise a script error when a script frame is active, or log an error to the supplied category.
    pub fn raise_script_error_or_log(&mut self, message: &str, category: &FScriptErrorLogCategory) {
        let dispatch = if self.can_raise_script_error() {
            EScriptErrorDispatch::ScriptError
        } else {
            EScriptErrorDispatch::LogError
        };
        self.records.push(FScriptErrorRecord {
            dispatch,
            category: category.name.clone(),
            message: message.to_string(),
        });
    }

    /// Raise a script warning when a script frame is active, or log a warning to the category.
    pub fn raise_script_warning_or_log(
        &mut self,
        message: &str,
        category: &FScriptErrorLogCategory,
    ) {
        let dispatch = if self.active_script_frame {
            EScriptErrorDispatch::ScriptWarning
        } else {
            EScriptErrorDispatch::LogWarning
        };
        self.records.push(FScriptErrorRecord {
            dispatch,
            category: category.name.clone(),
            message: message.to_string(),
        });
    }

    /// Record an error directly to LogRigVM matching UE::RigVM::Private::LogError.
    pub fn log_error(&mut self, message: &str) {
        self.records.push(FScriptErrorRecord {
            dispatch: EScriptErrorDispatch::LogError,
            category: "LogRigVM".to_string(),
            message: message.to_string(),
        });
    }
}
