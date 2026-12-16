/// World-scoped AI subsystem base class matching UE 6 UAISubsystem.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UAISubsystem {
    pub subsystem_name: String,
    pub initialized: bool,
}

impl UAISubsystem {
    /// Construct a named AI subsystem.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            subsystem_name: name.into(),
            initialized: false,
        }
    }

    /// Initialize this subsystem for world play.
    pub fn initialize(&mut self) {
        self.initialized = true;
    }

    /// Tear down this subsystem when world ends.
    pub fn deinitialize(&mut self) {
        self.initialized = false;
    }
}
