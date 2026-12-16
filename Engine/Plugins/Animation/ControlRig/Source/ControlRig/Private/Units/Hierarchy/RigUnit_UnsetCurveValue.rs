use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Clears/unsets a named curve value back to default matching UE 6 FRigUnit_UnsetCurveValue.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitUnsetCurveValue {
    pub curve: String,
    pub cached_curve_index: FCachedRigElement,
}

impl FRigUnit for FRigUnitUnsetCurveValue {
    /// Reset `curve` value to `0.0` in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.curve.clone(), ERigElementType::Curve);
        if let Some(idx) = context.hierarchy.index_of(&key) {
            context.hierarchy.set_curve_value(idx, 0.0);
        }
    }
}
