/// AIModule startup and shutdown lifecycle matching UE 6 FAIModule.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FAIModule {
    pub initialized: bool,
}

impl FAIModule {
    /// Start up the AIModule runtime.
    pub fn startup_module(&mut self) {
        self.initialized = true;
    }

    /// Shut down the AIModule runtime.
    pub fn shutdown_module(&mut self) {
        self.initialized = false;
    }
}
