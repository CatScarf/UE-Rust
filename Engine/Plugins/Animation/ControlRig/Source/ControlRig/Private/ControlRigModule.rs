/// Module lifecycle controller matching UE 6 FControlRigModule.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigModule {
    started: bool,
    manipulator_types_registered: Vec<String>,
}

impl FControlRigModule {
    /// Initialize the ControlRig module and default runtime providers.
    pub fn startup_module(&mut self) {
        self.started = true;
    }

    /// Tear down the ControlRig module and release registered providers.
    pub fn shutdown_module(&mut self) {
        self.manipulator_types_registered.clear();
        self.started = false;
    }

    /// Return true when the ControlRig module is active.
    pub fn is_started(&self) -> bool {
        self.started
    }

    /// Register a manipulator descriptor type name.
    pub fn register_manipulator(&mut self, type_name: impl Into<String>) {
        let name = type_name.into();
        if !self.manipulator_types_registered.contains(&name) {
            self.manipulator_types_registered.push(name);
        }
    }
}
