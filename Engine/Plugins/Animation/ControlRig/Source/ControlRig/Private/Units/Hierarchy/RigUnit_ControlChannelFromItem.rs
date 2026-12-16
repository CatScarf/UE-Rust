use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Reads a float animation channel addressed by FRigElementKey matching UE 6 FRigUnit_GetFloatAnimationChannelFromItem.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitGetFloatAnimationChannelFromItem {
    pub item: FRigElementKey,
    pub initial: bool,
    pub value: f32,
}

impl FRigUnit for FRigUnitGetFloatAnimationChannelFromItem {
    /// Read the curve/channel value associated with `item`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.item.name.clone(), ERigElementType::Curve);
        self.value = context
            .hierarchy
            .index_of(&self.item)
            .or_else(|| context.hierarchy.index_of(&key))
            .and_then(|i| context.hierarchy.curve_value(i))
            .unwrap_or(0.0);
    }
}

/// Writes a float animation channel addressed by FRigElementKey matching UE 6 FRigUnit_SetFloatAnimationChannelFromItem.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitSetFloatAnimationChannelFromItem {
    pub item: FRigElementKey,
    pub initial: bool,
    pub value: f32,
}

impl FRigUnit for FRigUnitSetFloatAnimationChannelFromItem {
    /// Write `value` into the curve/channel associated with `item`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.item.name.clone(), ERigElementType::Curve);
        if let Some(idx) = context
            .hierarchy
            .index_of(&self.item)
            .or_else(|| context.hierarchy.index_of(&key))
        {
            context.hierarchy.set_curve_value(idx, self.value);
        }
    }
}
