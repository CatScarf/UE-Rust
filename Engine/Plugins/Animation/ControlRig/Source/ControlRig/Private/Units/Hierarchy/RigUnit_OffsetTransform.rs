use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Applies a weighted offset transform to an item matching UE 6 FRigUnit_OffsetTransformForItem.
#[derive(Debug, Clone)]
pub struct FRigUnitOffsetTransformForItem {
    pub item: FRigElementKey,
    pub offset_transform: FTransform,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_index: FCachedRigElement,
}

impl Default for FRigUnitOffsetTransformForItem {
    /// Initialize with identity offset and unit weight.
    fn default() -> Self {
        Self {
            item: FRigElementKey::default(),
            offset_transform: FTransform::identity(),
            weight: 1.0,
            propagate_to_children: false,
            cached_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitOffsetTransformForItem {
    /// Post-multiply `offset_transform` onto `item`'s current global transform.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let Some(idx) = context.hierarchy.index_of(&self.item) else {
            return;
        };
        let current = context
            .hierarchy
            .get_transform(idx, ERigTransformType::CurrentGlobal);
        let target = FRigVMFunctionMathTransformOps::mul(&self.offset_transform, &current);
        context.hierarchy.set_transform(
            idx,
            target,
            ERigTransformType::CurrentGlobal,
            self.propagate_to_children,
        );
    }
}
