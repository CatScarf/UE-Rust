use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::rig_unit_control::FRigUnitControl;
use ue_core::transform::FTransform;

/// Legacy static-mesh-backed control unit matching UE 6 FRigUnit_Control_StaticMesh.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitControlStaticMesh {
    pub base: FRigUnitControl,
    pub mesh_transform: FTransform,
}

impl Default for FRigUnitControlStaticMesh {
    /// Initialize with identity base control and identity mesh transform.
    fn default() -> Self {
        Self {
            base: FRigUnitControl::default(),
            mesh_transform: FTransform::identity(),
        }
    }
}

impl FRigUnit for FRigUnitControlStaticMesh {
    /// Delegate execution to the base FRigUnitControl.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.base.execute(context);
    }
}
