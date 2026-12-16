use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Recomputes global transforms for `item` and optionally its children matching UE 6 FRigUnit_PropagateTransform.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitPropagateTransform {
    pub item: FRigElementKey,
    pub recompute_global: bool,
    pub apply_to_children: bool,
    pub recursive: bool,
    pub cached_index: FCachedRigElement,
}

impl FRigUnit for FRigUnitPropagateTransform {
    /// Re-apply `item`'s current local transform with propagation to children.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let Some(idx) = context.hierarchy.index_of(&self.item) else {
            return;
        };
        if self.recompute_global {
            let local = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentLocal);
            context.hierarchy.set_transform(
                idx,
                local,
                ERigTransformType::CurrentLocal,
                self.apply_to_children,
            );
        }
    }
}
