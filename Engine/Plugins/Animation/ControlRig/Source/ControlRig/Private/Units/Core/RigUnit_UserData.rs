use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Polymorphic user-data lookup unit matching UE 6 FRigDispatch_GetUserData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigDispatchGetUserData {
    pub namespace: String,
    pub path: String,
    pub default_value: String,
    pub result: String,
    pub found: bool,
}

impl FRigUnit for FRigDispatchGetUserData {
    /// Resolve `(namespace, path)` from `context.unit_context.user_data`, falling back to `default_value`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if let Some(val) = context
            .unit_context
            .find_user_data(&self.namespace, &self.path)
        {
            self.result = val.to_string();
            self.found = true;
        } else {
            self.result = self.default_value.clone();
            self.found = false;
        }
    }
}

/// Rig unit attaching a shape library referenced by user data matching UE 6 FRigUnit_SetupShapeLibraryFromUserData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitSetupShapeLibraryFromUserData {
    pub namespace: String,
    pub path: String,
    pub library_name: String,
    pub log_shape_libraries: bool,
    pub found: bool,
}

impl FRigUnit for FRigUnitSetupShapeLibraryFromUserData {
    /// Verify whether the referenced shape library entry exists in user data.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.found = context
            .unit_context
            .find_user_data(&self.namespace, &self.path)
            .is_some();
    }
}

/// Rig unit checking whether a named shape exists in attached shape libraries matching UE 6 FRigUnit_ShapeExists.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitShapeExists {
    pub shape_name: String,
    pub result: bool,
}

impl FRigUnit for FRigUnitShapeExists {
    /// Query `context.unit_context.shape_exists(&self.shape_name)`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.result = context.unit_context.shape_exists(&self.shape_name);
    }
}
