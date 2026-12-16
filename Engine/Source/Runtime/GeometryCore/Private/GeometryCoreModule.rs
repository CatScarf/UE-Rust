/// GeometryCore runtime module metadata matching UE 6 FGeometryCoreModule.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FGeometryCoreModule {
    pub initialized: bool,
}

impl FGeometryCoreModule {
    /// Mark the GeometryCore runtime module initialized.
    pub fn startup_module(&mut self) {
        self.initialized = true;
    }

    /// Mark the GeometryCore runtime module shut down.
    pub fn shutdown_module(&mut self) {
        self.initialized = false;
    }
}
