use crate::rig_vm_draw_instruction::ERigVMDepthPriority;
use crate::rig_vm_draw_interface::FRigVMDrawInterface;
use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Transform visualization mode matching UE 6 ERigUnitDebugTransformMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigUnitDebugTransformMode {
    Point,
    #[default]
    Axes,
    Box,
}

/// Single-transform debug draw node matching UE 6 FRigVMFunction_DebugTransformMutableNoSpace.
#[derive(Debug, Clone)]
pub struct FRigVMFunctionDebugTransformMutableNoSpace {
    pub transform: FTransform,
    pub mode: ERigUnitDebugTransformMode,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub scale: f32,
    pub world_offset: FTransform,
    pub enabled: bool,
    pub depth_priority: ERigVMDepthPriority,
    pub lifetime: f32,
}

impl Default for FRigVMFunctionDebugTransformMutableNoSpace {
    /// Construct default enabled axes debug transform parameters.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            mode: ERigUnitDebugTransformMode::Axes,
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            scale: 10.0,
            world_offset: FTransform::identity(),
            enabled: true,
            depth_priority: ERigVMDepthPriority::Foreground,
            lifetime: -1.0,
        }
    }
}

impl FRigVMFunctionDebugTransformMutableNoSpace {
    /// Emit axes, point, or scaled box instructions for the transform.
    pub fn execute(&self, draw_interface: &mut FRigVMDrawInterface) {
        if !self.enabled {
            return;
        }
        match self.mode {
            ERigUnitDebugTransformMode::Axes => draw_interface.draw_axes(
                self.world_offset,
                self.transform,
                self.scale,
                self.thickness,
                self.depth_priority,
                self.lifetime,
            ),
            ERigUnitDebugTransformMode::Point => draw_interface.draw_point(
                self.world_offset,
                self.transform.translation,
                self.scale,
                self.color,
                self.depth_priority,
                self.lifetime,
            ),
            ERigUnitDebugTransformMode::Box => {
                let mut scaled = self.transform;
                let s = f64::from(self.scale);
                scaled.scale = [
                    scaled.scale[0] * s,
                    scaled.scale[1] * s,
                    scaled.scale[2] * s,
                ];
                draw_interface.draw_box(
                    self.world_offset,
                    scaled,
                    self.color,
                    self.thickness,
                    self.depth_priority,
                    self.lifetime,
                );
            }
        }
    }
}

/// Array transform debug drawer with optional parent links matching DebugTransformArrayMutableNoSpace.
#[allow(clippy::too_many_arguments)]
pub fn execute_debug_transform_array(
    draw_interface: &mut FRigVMDrawInterface,
    transforms: &[FTransform],
    parent_indices: &[i32],
    mode: ERigUnitDebugTransformMode,
    color: FRigVMLinearColor,
    thickness: f32,
    scale: f32,
    world_offset: FTransform,
    enabled: bool,
) {
    if !enabled || transforms.is_empty() {
        return;
    }
    for &transform in transforms {
        let single = FRigVMFunctionDebugTransformMutableNoSpace {
            transform,
            mode,
            color,
            thickness,
            scale,
            world_offset,
            enabled,
            ..FRigVMFunctionDebugTransformMutableNoSpace::default()
        };
        single.execute(draw_interface);
    }
    if parent_indices.len() == transforms.len() {
        for (idx, &parent) in parent_indices.iter().enumerate() {
            if let Ok(p) = usize::try_from(parent)
                && let Some(parent_xform) = transforms.get(p)
            {
                draw_interface.draw_line(
                    world_offset,
                    transforms[idx].translation,
                    parent_xform.translation,
                    color,
                    thickness,
                    ERigVMDepthPriority::Foreground,
                    -1.0,
                );
            }
        }
    }
}
