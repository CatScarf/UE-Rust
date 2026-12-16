use crate::rig_vm_draw_instruction::ERigVMDepthPriority;
use crate::rig_vm_draw_interface::FRigVMDrawInterface;
use crate::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::{FQuat, FTransform};

/// Visual debug vector display mode matching UE 6 ERigUnitVisualDebugPointMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigUnitVisualDebugPointMode {
    #[default]
    Point,
    Vector,
}

/// Emit a visual debug vector point or scaled arrow matching VisualDebugVectorNoSpace.
#[allow(clippy::too_many_arguments)]
pub fn execute_visual_debug_vector(
    draw_interface: &mut FRigVMDrawInterface,
    value: [f64; 3],
    enabled: bool,
    mode: ERigUnitVisualDebugPointMode,
    color: FRigVMLinearColor,
    thickness: f32,
    scale: f32,
) {
    if !enabled {
        return;
    }
    match mode {
        ERigUnitVisualDebugPointMode::Point => draw_interface.draw_point(
            FTransform::identity(),
            value,
            thickness,
            color,
            ERigVMDepthPriority::Foreground,
            -1.0,
        ),
        ERigUnitVisualDebugPointMode::Vector => {
            let s = f64::from(scale);
            draw_interface.draw_line(
                FTransform::identity(),
                [0.0; 3],
                [value[0] * s, value[1] * s, value[2] * s],
                color,
                thickness,
                ERigVMDepthPriority::Foreground,
                -1.0,
            );
        }
    }
}

/// Emit visual debug axes for a quaternion matching VisualDebugQuatNoSpace.
pub fn execute_visual_debug_quat(
    draw_interface: &mut FRigVMDrawInterface,
    rotation: FQuat,
    enabled: bool,
    thickness: f32,
    scale: f32,
) {
    let xform = FTransform {
        rotation,
        ..FTransform::identity()
    };
    execute_visual_debug_transform(draw_interface, xform, enabled, thickness, scale);
}

/// Emit visual debug axes for a transform matching VisualDebugTransformNoSpace.
pub fn execute_visual_debug_transform(
    draw_interface: &mut FRigVMDrawInterface,
    transform: FTransform,
    enabled: bool,
    thickness: f32,
    scale: f32,
) {
    if !enabled {
        return;
    }
    draw_interface.draw_axes(
        FTransform::identity(),
        transform,
        scale,
        thickness,
        ERigVMDepthPriority::Foreground,
        -1.0,
    );
}
