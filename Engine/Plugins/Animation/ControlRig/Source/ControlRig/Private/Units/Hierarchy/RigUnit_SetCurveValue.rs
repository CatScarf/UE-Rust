use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Writes a named animation curve scalar value matching UE 6 FRigUnit_SetCurveValue.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSetCurveValue {
    pub curve: String,
    pub value: f32,
    pub cached_curve_index: FCachedRigElement,
}

impl FRigUnit for FRigUnitSetCurveValue {
    /// Set `curve`'s scalar value inside `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.curve.clone(), ERigElementType::Curve);
        if let Some(idx) = context.hierarchy.index_of(&key) {
            context.hierarchy.set_curve_value(idx, self.value);
        }
    }
}
