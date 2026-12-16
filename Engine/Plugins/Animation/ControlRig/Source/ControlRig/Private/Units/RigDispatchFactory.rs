use crate::rig_unit_context::{FControlRigExecuteContext, FRigUnitContext};

/// Base descriptor for ControlRig polymorphic RigVM dispatch factories matching UE 6 FRigDispatchFactory.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigDispatchFactory {
    pub factory_name: String,
    pub execute_context_type: String,
}

impl FRigDispatchFactory {
    /// Construct a dispatch factory bound to `FControlRigExecuteContext`.
    pub fn new(factory_name: impl Into<String>) -> Self {
        Self {
            factory_name: factory_name.into(),
            execute_context_type: "FControlRigExecuteContext".to_string(),
        }
    }

    /// Return the canonical dependency struct names registered by FRigDispatchFactory.
    pub fn dependency_type_names() -> [&'static str; 3] {
        [
            "FControlRigExecuteContext",
            "FRigElementKey",
            "FCachedRigElement",
        ]
    }

    /// Borrow the FRigUnitContext embedded in `context`.
    pub fn rig_unit_context(context: &FControlRigExecuteContext) -> &FRigUnitContext {
        &context.unit_context
    }
}
