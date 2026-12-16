use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::{FQuat, FTransform};

/// Vector visualization mode matching UE 6 ERigUnitVisualDebugPointMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigUnitVisualDebugPointMode {
    #[default]
    Point = 0,
    Vector = 1,
    Max = 2,
}

/// Visual debug draw node for a 3D vector matching UE 6 FRigUnit_VisualDebugVectorItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitVisualDebugVectorItemSpace {
    pub value: [f64; 3],
    pub enabled: bool,
    pub mode: ERigUnitVisualDebugPointMode,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub scale: f32,
    pub space: FRigElementKey,
}

impl Default for FRigUnitVisualDebugVectorItemSpace {
    /// Initialize with point mode, red color, and scale `1.0`.
    fn default() -> Self {
        Self {
            value: [0.0; 3],
            enabled: true,
            mode: ERigUnitVisualDebugPointMode::Point,
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 1.0,
            scale: 1.0,
            space: FRigElementKey::default(),
        }
    }
}

impl FRigUnit for FRigUnitVisualDebugVectorItemSpace {
    /// Draw a point or origin-to-value vector line via FRigVMDrawInterface.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        let world = FTransform::identity();
        match self.mode {
            ERigUnitVisualDebugPointMode::Point | ERigUnitVisualDebugPointMode::Max => {
                context.draw_interface.draw_point(
                    world,
                    self.value,
                    self.scale,
                    self.color,
                    ERigVMDepthPriority::default(),
                    -1.0,
                );
            }
            ERigUnitVisualDebugPointMode::Vector => {
                let end = [
                    self.value[0] * f64::from(self.scale),
                    self.value[1] * f64::from(self.scale),
                    self.value[2] * f64::from(self.scale),
                ];
                context.draw_interface.draw_line(
                    world,
                    [0.0; 3],
                    end,
                    self.color,
                    self.thickness,
                    ERigVMDepthPriority::default(),
                    -1.0,
                );
            }
        }
    }
}

/// Visual debug draw node for a quaternion matching UE 6 FRigUnit_VisualDebugQuatItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitVisualDebugQuatItemSpace {
    pub value: FQuat,
    pub enabled: bool,
    pub thickness: f32,
    pub scale: f32,
    pub space: FRigElementKey,
}

impl Default for FRigUnitVisualDebugQuatItemSpace {
    /// Initialize with identity quaternion and scale `10.0`.
    fn default() -> Self {
        Self {
            value: FQuat([0.0, 0.0, 0.0, 1.0]),
            enabled: true,
            thickness: 1.0,
            scale: 10.0,
            space: FRigElementKey::default(),
        }
    }
}

impl FRigUnit for FRigUnitVisualDebugQuatItemSpace {
    /// Draw rotated coordinate axes representing `value`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        let xf = FTransform {
            rotation: self.value,
            translation: [0.0; 3],
            scale: [1.0; 3],
        };
        context.draw_interface.draw_axes(
            FTransform::identity(),
            xf,
            self.scale,
            self.thickness,
            ERigVMDepthPriority::default(),
            -1.0,
        );
    }
}
