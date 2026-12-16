use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Draws a polyline strip connecting `points` matching UE 6 FRigUnit_DebugLineStrip / ItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDebugLineStripItemSpace {
    pub points: Vec<[f64; 3]>,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub space: FRigElementKey,
    pub world_offset: FTransform,
    pub enabled: bool,
}

impl Default for FRigUnitDebugLineStripItemSpace {
    /// Initialize with empty point strip, red color, and enabled flag set.
    fn default() -> Self {
        Self {
            points: Vec::new(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            space: FRigElementKey::default(),
            world_offset: FTransform::identity(),
            enabled: true,
        }
    }
}

impl FRigUnit for FRigUnitDebugLineStripItemSpace {
    /// Emit a debug line-strip draw instruction when `enabled` is true and at least two points exist.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled || self.points.len() < 2 {
            return;
        }
        context.draw_interface.draw_line_strip(
            self.world_offset,
            &self.points,
            self.color,
            self.thickness,
            ERigVMDepthPriority::default(),
            -1.0,
        );
    }
}
