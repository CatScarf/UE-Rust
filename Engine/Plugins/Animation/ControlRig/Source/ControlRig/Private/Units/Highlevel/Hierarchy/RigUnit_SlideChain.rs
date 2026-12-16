use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library as math_lib;

/// Slides items along their own arc-length polyline matching UE 6 FRigUnit_SlideChainItemArray.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSlideChainItemArray {
    pub items: Vec<FRigElementKey>,
    pub slide_amount: f32,
    pub propagate_to_children: bool,
}

impl FRigUnit for FRigUnitSlideChainItemArray {
    /// Resample item global positions shifted along the chain polyline by `slide_amount`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.items.len() < 2 || self.slide_amount.abs() <= 1.0e-6 {
            return;
        }
        let mut indices = Vec::with_capacity(self.items.len());
        let mut pts = Vec::with_capacity(self.items.len());
        for key in &self.items {
            let Some(idx) = context.hierarchy.index_of(key) else {
                return;
            };
            indices.push(idx);
            pts.push(
                context
                    .hierarchy
                    .get_transform(idx, ERigTransformType::CurrentGlobal)
                    .translation,
            );
        }
        let mut cum = Vec::with_capacity(pts.len());
        cum.push(0.0f64);
        for w in pts.windows(2) {
            let prev = *cum.last().unwrap_or(&0.0);
            cum.push(prev + math_lib::vec3_len(math_lib::vec3_sub(w[1], w[0])));
        }
        let total = *cum.last().unwrap_or(&0.0);
        if total <= 1.0e-6 {
            return;
        }
        let shift = f64::from(self.slide_amount) * total;
        for (i, &idx) in indices.iter().enumerate() {
            let s = (cum[i] + shift).clamp(0.0, total);
            let mut pos = pts[0];
            for seg in 0..(pts.len() - 1) {
                if s <= cum[seg + 1] || seg + 2 == pts.len() {
                    let span = (cum[seg + 1] - cum[seg]).max(1.0e-8);
                    let a = ((s - cum[seg]) / span).clamp(0.0, 1.0);
                    pos = math_lib::vec3_lerp(pts[seg], pts[seg + 1], a);
                    break;
                }
            }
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
