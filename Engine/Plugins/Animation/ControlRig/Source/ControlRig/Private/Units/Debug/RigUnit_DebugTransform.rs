use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use ue_core::transform::FTransform;

/// Debug visualization style for a transform matching UE 6 ERigUnitDebugTransformMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigUnitDebugTransformMode {
    #[default]
    Point = 0,
    Axes = 1,
    Box = 2,
    Max = 3,
}

/// Draws a debug transform as point, axes, or box matching UE 6 FRigUnit_DebugTransformMutableItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDebugTransformMutableItemSpace {
    pub transform: FTransform,
    pub mode: ERigUnitDebugTransformMode,
    pub color: rig_vm::rig_vm_variant::FRigVMLinearColor,
    pub thickness: f32,
    pub scale: f32,
    pub space: FRigElementKey,
    pub world_offset: FTransform,
    pub enabled: bool,
}

impl Default for FRigUnitDebugTransformMutableItemSpace {
    /// Initialize with Axes mode, scale `10.0`, and identity transforms.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            mode: ERigUnitDebugTransformMode::Axes,
            color: rig_vm::rig_vm_variant::FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 1.0,
            scale: 10.0,
            space: FRigElementKey::default(),
            world_offset: FTransform::identity(),
            enabled: true,
        }
    }
}

impl FRigUnit for FRigUnitDebugTransformMutableItemSpace {
    /// Emit point, axes, or box draw instructions for `transform`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        match self.mode {
            ERigUnitDebugTransformMode::Point => {
                context.draw_interface.draw_point(
                    self.world_offset,
                    self.transform.translation,
                    self.scale,
                    self.color,
                    ERigVMDepthPriority::default(),
                    -1.0,
                );
            }
            ERigUnitDebugTransformMode::Axes | ERigUnitDebugTransformMode::Max => {
                context.draw_interface.draw_axes(
                    self.world_offset,
                    self.transform,
                    self.scale,
                    self.thickness,
                    ERigVMDepthPriority::default(),
                    -1.0,
                );
            }
            ERigUnitDebugTransformMode::Box => {
                context.draw_interface.draw_box(
                    self.world_offset,
                    self.transform,
                    self.color,
                    self.thickness,
                    ERigVMDepthPriority::default(),
                    -1.0,
                );
            }
        }
    }
}
