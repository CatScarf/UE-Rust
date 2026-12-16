use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_draw_instruction::ERigVMDepthPriority;
use rig_vm::rig_vm_math_library::FRigVMFourPointBezier;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Draws a cubic Bezier curve via FRigVMDrawInterface matching UE 6 FRigUnit_DebugBezier / ItemSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDebugBezierItemSpace {
    pub bezier: FRigVMFourPointBezier,
    pub minimum_u: f32,
    pub maximum_u: f32,
    pub color: FRigVMLinearColor,
    pub thickness: f32,
    pub detail: i32,
    pub space: FRigElementKey,
    pub world_offset: FTransform,
    pub enabled: bool,
}

impl Default for FRigUnitDebugBezierItemSpace {
    /// Initialize with `[0, 1]` parameter domain, red color, and detail `16`.
    fn default() -> Self {
        Self {
            bezier: FRigVMFourPointBezier::default(),
            minimum_u: 0.0,
            maximum_u: 1.0,
            color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            thickness: 0.0,
            detail: 16,
            space: FRigElementKey::default(),
            world_offset: FTransform::identity(),
            enabled: true,
        }
    }
}

impl FRigUnit for FRigUnitDebugBezierItemSpace {
    /// Sample the cubic Bezier curve and emit a debug line strip when `enabled` is true.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enabled {
            return;
        }
        let steps = self.detail.max(2) as usize;
        let mut pts = Vec::with_capacity(steps);
        let denom = (steps - 1) as f64;
        for i in 0..steps {
            let alpha = i as f64 / denom;
            let t = f64::from(self.minimum_u)
                + (f64::from(self.maximum_u) - f64::from(self.minimum_u)) * alpha;
            let u = 1.0 - t;
            let w0 = u * u * u;
            let w1 = 3.0 * u * u * t;
            let w2 = 3.0 * u * t * t;
            let w3 = t * t * t;
            pts.push([
                w0 * self.bezier.a[0]
                    + w1 * self.bezier.b[0]
                    + w2 * self.bezier.c[0]
                    + w3 * self.bezier.d[0],
                w0 * self.bezier.a[1]
                    + w1 * self.bezier.b[1]
                    + w2 * self.bezier.c[1]
                    + w3 * self.bezier.d[1],
                w0 * self.bezier.a[2]
                    + w1 * self.bezier.b[2]
                    + w2 * self.bezier.c[2]
                    + w3 * self.bezier.d[2],
            ]);
        }
        context.draw_interface.draw_line_strip(
            self.world_offset,
            &pts,
            self.color,
            self.thickness,
            ERigVMDepthPriority::default(),
            -1.0,
        );
    }
}
