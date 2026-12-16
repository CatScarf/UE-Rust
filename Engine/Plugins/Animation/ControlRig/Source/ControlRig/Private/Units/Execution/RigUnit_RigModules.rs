use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Resolves a connector to its connected hierarchy target matching UE 6 FRigUnit_ResolveConnector.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitResolveConnector {
    pub connector: FRigElementKey,
    pub skip_socket: bool,
    pub result: FRigElementKey,
    pub is_connected: bool,
}

impl FRigUnit for FRigUnitResolveConnector {
    /// Resolve `connector` through `context.unit_context.connection_resolve`, optionally skipping socket parents.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let resolve = &context.unit_context.connection_resolve;
        if resolve.connector == self.connector
            && let Some(first) = resolve.matches.first()
        {
            let mut key = first.key.clone();
            if self.skip_socket
                && key.element_type == ERigElementType::Socket
                && let Some(idx) = context.hierarchy.index_of(&key)
                && let Some(parent_idx) = context.hierarchy.first_parent_index(idx)
                && let Some(parent_elem) = context.hierarchy.element(parent_idx)
            {
                key = parent_elem.base.key.clone();
            }
            self.result = key;
            self.is_connected = true;
            return;
        }
        self.result = FRigElementKey::default();
        self.is_connected = false;
    }
}

/// Resolves an array connector to all connected targets matching UE 6 FRigUnit_ResolveArrayConnector.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitResolveArrayConnector {
    pub connector: FRigElementKey,
    pub skip_socket: bool,
    pub result: Vec<FRigElementKey>,
    pub is_connected: bool,
}

impl FRigUnit for FRigUnitResolveArrayConnector {
    /// Collect all matched targets for `connector`, optionally skipping socket parents.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.result.clear();
        let resolve = &context.unit_context.connection_resolve;
        if resolve.connector == self.connector {
            for m in &resolve.matches {
                let mut key = m.key.clone();
                if self.skip_socket
                    && key.element_type == ERigElementType::Socket
                    && let Some(idx) = context.hierarchy.index_of(&key)
                    && let Some(parent_idx) = context.hierarchy.first_parent_index(idx)
                    && let Some(parent_elem) = context.hierarchy.element(parent_idx)
                {
                    key = parent_elem.base.key.clone();
                }
                self.result.push(key);
            }
        }
        self.is_connected = !self.result.is_empty();
    }
}

/// Returns the active module's namespace prefix matching UE 6 FRigUnit_GetCurrentNameSpace.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitGetCurrentNameSpace {
    pub namespace: String,
}

impl FRigUnit for FRigUnitGetCurrentNameSpace {
    /// Copy `context.module_name_prefix` into `self.namespace`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.namespace = context.module_name_prefix.clone();
    }
}

/// Toggles visibility of module config variables in the editor matching UE 6 FRigUnit_SetModuleVariableVisibility.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitSetModuleVariableVisibility {
    pub variable_names: Vec<String>,
    pub visible: bool,
}

impl FRigUnit for FRigUnitSetModuleVariableVisibility {
    /// No-op at runtime; records variable visibility intent.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {}
}
