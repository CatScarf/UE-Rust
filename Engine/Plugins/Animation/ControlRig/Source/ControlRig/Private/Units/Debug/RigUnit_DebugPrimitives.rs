use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Draws a debug rectangle primitive matching UE 6 FRigUnit_DebugRectangle / ItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDebugRectangleItemSpace {
    pub transform: FTransform,
    pub color: FRigVMLinearColor,
    pub scale: f32,
    pub thickness: f32,
    pub space: FRigElementKey,
    pub world_offset: FTransform,
    pub enabled: bool,
}

impl Default for FRigUnitDebugRectangleItemSpace {
    /// Initialize with scale `10.0`, red color, and identity transforms.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            scale: 10.0,
            thickness: 0.0,
            space: FRigElementKey::default(),
            world_offset: FTransform::identity(),
            enabled: true,
        }
    }
}

impl FRigUnit for FRigUnitDebugRectangleItemSpace {
    /// Emit a debug rectangle instruction when `enabled` is true.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        context.draw_interface.draw_rectangle(
            self.world_offset,
            self.transform,
            self.scale,
            self.color,
            self.thickness,
            ERigVMDepthPriority::default(),
            -1.0,
        );
    }
}

/// Draws a debug arc primitive matching UE 6 FRigUnit_DebugArc / ItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDebugArcItemSpace {
    pub transform: FTransform,
    pub color: FRigVMLinearColor,
    pub radius: f32,
    pub minimum_degrees: f32,
    pub maximum_degrees: f32,
    pub thickness: f32,
    pub detail: i32,
    pub space: FRigElementKey,
    pub world_offset: FTransform,
    pub enabled: bool,
}

impl Default for FRigUnitDebugArcItemSpace {
    /// Initialize with radius `10.0`, `0..180` degree span, and detail `16`.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            radius: 10.0,
            minimum_degrees: 0.0,
            maximum_degrees: 180.0,
            thickness: 0.0,
            detail: 16,
            space: FRigElementKey::default(),
            world_offset: FTransform::identity(),
            enabled: true,
        }
    }
}

impl FRigUnit for FRigUnitDebugArcItemSpace {
    /// Emit a debug arc instruction when `enabled` is true.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        context.draw_interface.draw_arc(
            self.world_offset,
            self.transform,
            self.radius,
            self.minimum_degrees.to_radians(),
            self.maximum_degrees.to_radians(),
            self.color,
            self.thickness,
            self.detail.max(3),
            ERigVMDepthPriority::default(),
            -1.0,
        );
    }
}
