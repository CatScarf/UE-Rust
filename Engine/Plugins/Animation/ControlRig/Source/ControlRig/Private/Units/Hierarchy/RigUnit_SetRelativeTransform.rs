use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Sets `child` transform relative to `parent` item matching UE 6 FRigUnit_SetRelativeTransformForItem.
#[derive(Debug, Clone)]
pub struct FRigUnitSetRelativeTransformForItem {
    pub child: FRigElementKey,
    pub parent: FRigElementKey,
    pub parent_initial: bool,
    pub value: FTransform,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_child: FCachedRigElement,
    pub cached_parent: FCachedRigElement,
}

impl Default for FRigUnitSetRelativeTransformForItem {
    /// Initialize with identity relative value and unit weight.
    fn default() -> Self {
        Self {
            child: FRigElementKey::default(),
            parent: FRigElementKey::default(),
            parent_initial: false,
            value: FTransform::identity(),
            weight: 1.0,
            propagate_to_children: false,
            cached_child: FCachedRigElement::default(),
            cached_parent: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetRelativeTransformForItem {
    /// Multiply `value` by `parent`'s transform and write onto `child`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let Some(c_idx) = context.hierarchy.index_of(&self.child) else {
            return;
        };
        let target = if let Some(p_idx) = context.hierarchy.index_of(&self.parent) {
            let p_type = if self.parent_initial {
                ERigTransformType::InitialGlobal
            } else {
                ERigTransformType::CurrentGlobal
            };
            let p_xf = context.hierarchy.get_transform(p_idx, p_type);
            FRigVMFunctionMathTransformOps::mul(&self.value, &p_xf)
        } else {
            self.value
        };
        context.hierarchy.set_transform(
            c_idx,
            target,
            ERigTransformType::CurrentGlobal,
            self.propagate_to_children,
        );
    }
}
