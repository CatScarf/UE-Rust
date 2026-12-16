/// Module lifecycle state matching UE 6 FNavigationSystemModule.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FNavigationSystemModule {
    pub initialized: bool,
}

impl FNavigationSystemModule {
    /// Start up the NavigationSystem module.
    pub fn startup_module(&mut self) {
        self.initialized = true;
    }

    /// Shut down the NavigationSystem module.
    pub fn shutdown_module(&mut self) {
        self.initialized = false;
    }
}
