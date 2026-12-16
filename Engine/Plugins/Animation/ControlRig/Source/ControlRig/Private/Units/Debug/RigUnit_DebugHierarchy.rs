use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Draws debug axes for every transform element in the hierarchy matching UE 6 FRigUnit_DebugHierarchy.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDebugHierarchy {
    pub scale: f32,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub world_offset: FTransform,
    pub enabled: bool,
}

impl Default for FRigUnitDebugHierarchy {
    /// Initialize with scale `10.0`, red color, and identity world offset.
    fn default() -> Self {
        Self {
            scale: 10.0,
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            world_offset: FTransform::identity(),
            enabled: true,
        }
    }
}

impl FRigUnit for FRigUnitDebugHierarchy {
    /// Emit coordinate axes for every transform element in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        let count = context.hierarchy.num();
        for i in 0..count {
            let global = context
                .hierarchy
                .get_transform(i, ERigTransformType::CurrentGlobal);
            context.draw_interface.draw_axes(
                self.world_offset,
                global,
                self.scale,
                self.thickness,
                ERigVMDepthPriority::default(),
                -1.0,
            );
        }
    }
}
