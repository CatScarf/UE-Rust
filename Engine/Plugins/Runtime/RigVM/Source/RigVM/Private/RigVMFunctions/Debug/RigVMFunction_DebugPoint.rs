use crate::rig_vm_draw_instruction::ERigVMDepthPriority;
use crate::rig_vm_draw_interface::FRigVMDrawInterface;
use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Point rendering mode matching UE 6 ERigUnitDebugPointMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigUnitDebugPointMode {
    #[default]
    Point,
    Vector,
}

/// Debug point/vector draw function matching UE 6 FRigVMFunction_DebugPoint.
#[derive(Debug, Clone)]
pub struct FRigVMFunctionDebugPoint {
    pub vector: [f64; 3],
    pub mode: ERigUnitDebugPointMode,
    pub color: FRigVMLinearColor,
    pub scale: f32,
    pub thickness: f32,
    pub world_offset: FTransform,
    pub enabled: bool,
    pub depth_priority: ERigVMDepthPriority,
    pub lifetime: f32,
}

impl Default for FRigVMFunctionDebugPoint {
    /// Construct default enabled debug point parameters.
    fn default() -> Self {
        Self {
            vector: [0.0; 3],
            mode: ERigUnitDebugPointMode::Point,
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            scale: 1.0,
            thickness: 0.0,
            world_offset: FTransform::identity(),
            enabled: true,
            depth_priority: ERigVMDepthPriority::Foreground,
            lifetime: -1.0,
        }
    }
}

impl FRigVMFunctionDebugPoint {
    /// Emit either a debug point or an origin-to-vector line matching UE 6 StaticExecute.
    pub fn execute(&self, draw_interface: &mut FRigVMDrawInterface) {
        if !self.enabled {
            return;
        }
        match self.mode {
            ERigUnitDebugPointMode::Point => draw_interface.draw_point(
                self.world_offset,
                self.vector,
                self.scale,
                self.color,
                self.depth_priority,
                self.lifetime,
            ),
            ERigUnitDebugPointMode::Vector => draw_interface.draw_line(
                self.world_offset,
                [0.0; 3],
                self.vector,
                self.color,
                self.thickness,
                self.depth_priority,
                self.lifetime,
            ),
        }
    }
}
