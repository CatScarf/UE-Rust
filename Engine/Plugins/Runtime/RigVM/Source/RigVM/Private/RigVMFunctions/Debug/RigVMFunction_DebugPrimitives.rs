use crate::rig_vm_draw_instruction::ERigVMDepthPriority;
use crate::rig_vm_draw_interface::FRigVMDrawInterface;
use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Debug rectangle draw function matching UE 6 FRigVMFunction_DebugRectangleNoSpace.
#[derive(Debug, Clone)]
pub struct FRigVMFunctionDebugRectangleNoSpace {
    pub transform: FTransform,
    pub color: FRigVMLinearColor,
    pub scale: f32,
    pub thickness: f32,
    pub world_offset: FTransform,
    pub enabled: bool,
    pub depth_priority: ERigVMDepthPriority,
    pub lifetime: f32,
}

impl Default for FRigVMFunctionDebugRectangleNoSpace {
    /// Construct default enabled debug rectangle settings.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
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

impl FRigVMFunctionDebugRectangleNoSpace {
    /// Emit a debug rectangle instruction into the draw interface.
    pub fn execute(&self, draw_interface: &mut FRigVMDrawInterface) {
        if !self.enabled {
            return;
        }
        draw_interface.draw_rectangle(
            self.world_offset,
            self.transform,
            self.scale,
            self.color,
            self.thickness,
            self.depth_priority,
            self.lifetime,
        );
    }
}

/// Debug arc draw function matching UE 6 FRigVMFunction_DebugArcNoSpace.
#[derive(Debug, Clone)]
pub struct FRigVMFunctionDebugArcNoSpace {
    pub transform: FTransform,
    pub color: FRigVMLinearColor,
    pub radius: f32,
    pub minimum_degrees: f32,
    pub maximum_degrees: f32,
    pub thickness: f32,
    pub detail: i32,
    pub world_offset: FTransform,
    pub enabled: bool,
    pub depth_priority: ERigVMDepthPriority,
    pub lifetime: f32,
}

impl Default for FRigVMFunctionDebugArcNoSpace {
    /// Construct default enabled debug arc settings.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            radius: 10.0,
            minimum_degrees: 0.0,
            maximum_degrees: 180.0,
            thickness: 0.0,
            detail: 16,
            world_offset: FTransform::identity(),
            enabled: true,
            depth_priority: ERigVMDepthPriority::Foreground,
            lifetime: -1.0,
        }
    }
}

impl FRigVMFunctionDebugArcNoSpace {
    /// Emit a debug arc in radians into the draw interface.
    pub fn execute(&self, draw_interface: &mut FRigVMDrawInterface) {
        if !self.enabled {
            return;
        }
        draw_interface.draw_arc(
            self.world_offset,
            self.transform,
            self.radius,
            self.minimum_degrees.to_radians(),
            self.maximum_degrees.to_radians(),
            self.color,
            self.thickness,
            self.detail,
            self.depth_priority,
            self.lifetime,
        );
    }
}

/// Debug bounding-box draw function matching UE 6 FRigVMFunction_DebugBoxNoSpace.
#[derive(Debug, Clone)]
pub struct FRigVMFunctionDebugBoxNoSpace {
    pub box_min: [f64; 3],
    pub box_max: [f64; 3],
    pub box_is_valid: bool,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub world_offset: FTransform,
    pub enabled: bool,
    pub depth_priority: ERigVMDepthPriority,
    pub lifetime: f32,
}

impl Default for FRigVMFunctionDebugBoxNoSpace {
    /// Construct default invalid debug box settings.
    fn default() -> Self {
        Self {
            box_min: [0.0; 3],
            box_max: [0.0; 3],
            box_is_valid: false,
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            world_offset: FTransform::identity(),
            enabled: true,
            depth_priority: ERigVMDepthPriority::Foreground,
            lifetime: -1.0,
        }
    }
}

impl FRigVMFunctionDebugBoxNoSpace {
    /// Emit a centered scaled unit cube matching the AABB bounds.
    pub fn execute(&self, draw_interface: &mut FRigVMDrawInterface) {
        if !self.enabled || !self.box_is_valid {
            return;
        }
        let center = [
            0.5 * (self.box_min[0] + self.box_max[0]),
            0.5 * (self.box_min[1] + self.box_max[1]),
            0.5 * (self.box_min[2] + self.box_max[2]),
        ];
        let size = [
            self.box_max[0] - self.box_min[0],
            self.box_max[1] - self.box_min[1],
            self.box_max[2] - self.box_min[2],
        ];
        let xform = FTransform {
            translation: center,
            scale: size,
            ..FTransform::identity()
        };
        draw_interface.draw_box(
            self.world_offset,
            xform,
            self.color,
            self.thickness,
            self.depth_priority,
            self.lifetime,
        );
    }
}
