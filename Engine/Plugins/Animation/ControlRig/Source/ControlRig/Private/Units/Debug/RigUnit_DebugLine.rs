use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Draws a debug line segment between `a` and `b` matching UE 6 FRigUnit_DebugLine / ItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDebugLineItemSpace {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub space: FRigElementKey,
    pub world_offset: FTransform,
    pub enabled: bool,
}

impl Default for FRigUnitDebugLineItemSpace {
    /// Initialize with zero endpoints, red color, and enabled flag set.
    fn default() -> Self {
        Self {
            a: [0.0; 3],
            b: [0.0; 3],
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            space: FRigElementKey::default(),
            world_offset: FTransform::identity(),
            enabled: true,
        }
    }
}

impl FRigUnit for FRigUnitDebugLineItemSpace {
    /// Emit a debug line draw instruction when `enabled` is true.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        context.draw_interface.draw_line(
            self.world_offset,
            self.a,
            self.b,
            self.color,
            self.thickness,
            ERigVMDepthPriority::default(),
            -1.0,
        );
    }
}
