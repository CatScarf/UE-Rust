use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library::FRigVMFourPointBezier;

/// Fits a chain of bones along a cubic Bezier curve matching UE 6 FRigUnit_FitChainToCurveItemArray.
#[derive(Debug, Clone)]
pub struct FRigUnitFitChainToCurveItemArray {
    pub items: Vec<FRigElementKey>,
    pub bezier: FRigVMFourPointBezier,
    pub minimum: f32,
    pub maximum: f32,
    pub weight: f32,
    pub propagate_to_children: bool,
}

impl Default for FRigUnitFitChainToCurveItemArray {
    /// Initialize with `[0, 1]` parameter span and unit weight.
    fn default() -> Self {
        Self {
            items: Vec::new(),
            bezier: FRigVMFourPointBezier::default(),
            minimum: 0.0,
            maximum: 1.0,
            weight: 1.0,
            propagate_to_children: false,
        }
    }
}

impl FRigUnit for FRigUnitFitChainToCurveItemArray {
    /// Sample cubic Bezier positions across `[minimum, maximum]` and place each chain item on the curve.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 || self.items.is_empty() {
            return;
        }
        let n = self.items.len();
        let denom = n.saturating_sub(1).max(1) as f64;
        for (i, key) in self.items.iter().enumerate() {
            let Some(idx) = context.hierarchy.index_of(key) else {
                continue;
            };
            let alpha = i as f64 / denom;
            let t = f64::from(self.minimum)
                + (f64::from(self.maximum) - f64::from(self.minimum)) * alpha;
            let u = 1.0 - t;
            let pos = [
                u * u * u * self.bezier.a[0]
                    + 3.0 * u * u * t * self.bezier.b[0]
                    + 3.0 * u * t * t * self.bezier.c[0]
                    + t * t * t * self.bezier.d[0],
                u * u * u * self.bezier.a[1]
                    + 3.0 * u * u * t * self.bezier.b[1]
                    + 3.0 * u * t * t * self.bezier.c[1]
                    + t * t * t * self.bezier.d[1],
                u * u * u * self.bezier.a[2]
                    + 3.0 * u * u * t * self.bezier.b[2]
                    + 3.0 * u * t * t * self.bezier.c[2]
                    + t * t * t * self.bezier.d[2],
            ];
            let mut xf = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentGlobal);
            xf.translation = pos;
            context.hierarchy.set_transform(
                idx,
                xf,
                ERigTransformType::CurrentGlobal,
                self.propagate_to_children,
            );
        }
    }
}
