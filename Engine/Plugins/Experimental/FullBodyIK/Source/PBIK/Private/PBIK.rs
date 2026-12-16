/// Log category identifier matching UE 6 LogPBIKSolver.
pub const LOG_PBIK_SOLVER_CATEGORY: &str = "LogPBIKSolver";

/// Runtime module lifecycle state for the PBIK plugin.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FPBIKModule {
    started: bool,
}

impl FPBIKModule {
    /// Create a new PBIK module instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize module state after the PBIK plugin loads.
    pub fn startup_module(&mut self) {
        self.started = true;
    }

    /// Clean up module state before the PBIK plugin unloads.
    pub fn shutdown_module(&mut self) {
        self.started = false;
    }

    /// Return true while the PBIK module is started.
    pub fn is_started(&self) -> bool {
        self.started
    }

    /// Return the UE 6 log category name for the PBIK solver.
    pub fn log_category(&self) -> &'static str {
        LOG_PBIK_SOLVER_CATEGORY
    }
}
