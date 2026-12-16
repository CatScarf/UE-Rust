use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Reads a float animation channel value on a control matching UE 6 FRigUnit_GetFloatAnimationChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitGetFloatAnimationChannel {
    pub control: String,
    pub channel: String,
    pub initial: bool,
    pub value: f32,
}

impl FRigUnit for FRigUnitGetFloatAnimationChannel {
    /// Look up the animation channel curve value on `control`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(
            format!("{}.{}", self.control, self.channel),
            ERigElementType::Curve,
        );
        self.value = context
            .hierarchy
            .index_of(&key)
            .and_then(|i| context.hierarchy.curve_value(i))
            .unwrap_or(0.0);
    }
}

/// Writes a float animation channel value on a control matching UE 6 FRigUnit_SetFloatAnimationChannel.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitSetFloatAnimationChannel {
    pub control: String,
    pub channel: String,
    pub initial: bool,
    pub value: f32,
}

impl FRigUnit for FRigUnitSetFloatAnimationChannel {
    /// Store `value` on the matching control animation channel curve if present.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(
            format!("{}.{}", self.control, self.channel),
            ERigElementType::Curve,
        );
        if let Some(idx) = context.hierarchy.index_of(&key) {
            context.hierarchy.set_curve_value(idx, self.value);
        }
    }
}
