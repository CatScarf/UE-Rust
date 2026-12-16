use crate::rig_vm_draw_instruction::ERigVMDepthPriority;
use crate::rig_vm_draw_interface::FRigVMDrawInterface;
use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Debug polyline draw function matching UE 6 FRigVMFunction_DebugLineStripNoSpace.
#[derive(Debug, Clone)]
pub struct FRigVMFunctionDebugLineStripNoSpace {
    pub points: Vec<[f64; 3]>,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub world_offset: FTransform,
    pub enabled: bool,
    pub depth_priority: ERigVMDepthPriority,
    pub lifetime: f32,
}

impl Default for FRigVMFunctionDebugLineStripNoSpace {
    /// Construct default enabled red debug line-strip settings.
    fn default() -> Self {
        Self {
            points: Vec::new(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            world_offset: FTransform::identity(),
            enabled: true,
            depth_priority: ERigVMDepthPriority::Foreground,
            lifetime: -1.0,
        }
    }
}

impl FRigVMFunctionDebugLineStripNoSpace {
    /// Emit a polyline strip into the draw interface when enabled.
    pub fn execute(&self, draw_interface: &mut FRigVMDrawInterface) {
        if !self.enabled {
            return;
        }
        draw_interface.draw_line_strip(
            self.world_offset,
            &self.points,
            self.color,
            self.thickness,
            self.depth_priority,
            self.lifetime,
        );
    }
}
