use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Reads a named animation curve scalar value matching UE 6 FRigUnit_GetCurveValue.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitGetCurveValue {
    pub curve: String,
    pub valid: bool,
    pub value: f32,
    pub cached_curve_index: FCachedRigElement,
}

impl FRigUnit for FRigUnitGetCurveValue {
    /// Fetch `curve`'s scalar value and set `valid` if found.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.curve.clone(), ERigElementType::Curve);
        if let Some(idx) = context.hierarchy.index_of(&key)
            && let Some(val) = context.hierarchy.curve_value(idx)
        {
            self.value = val;
            self.valid = true;
        } else {
            self.value = 0.0;
            self.valid = false;
        }
    }
}
