use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Computes `child` transform relative to `parent` item matching UE 6 FRigUnit_GetRelativeTransformForItem.
#[derive(Debug, Clone)]
pub struct FRigUnitGetRelativeTransformForItem {
    pub child: FRigElementKey,
    pub child_initial: bool,
    pub parent: FRigElementKey,
    pub parent_initial: bool,
    pub relative_transform: FTransform,
    pub cached_child: FCachedRigElement,
    pub cached_parent: FCachedRigElement,
}

impl Default for FRigUnitGetRelativeTransformForItem {
    /// Initialize with current transforms and identity output.
    fn default() -> Self {
        Self {
            child: FRigElementKey::default(),
            child_initial: false,
            parent: FRigElementKey::default(),
            parent_initial: false,
            relative_transform: FTransform::identity(),
            cached_child: FCachedRigElement::default(),
            cached_parent: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetRelativeTransformForItem {
    /// Compute `child` global transform relative to `parent` global transform.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let Some(c_idx) = context.hierarchy.index_of(&self.child) else {
            self.relative_transform = FTransform::identity();
            return;
        };
        let c_type = if self.child_initial {
            ERigTransformType::InitialGlobal
        } else {
            ERigTransformType::CurrentGlobal
        };
        let c_xf = context.hierarchy.get_transform(c_idx, c_type);
        if let Some(p_idx) = context.hierarchy.index_of(&self.parent) {
            let p_type = if self.parent_initial {
                ERigTransformType::InitialGlobal
            } else {
                ERigTransformType::CurrentGlobal
            };
            let p_xf = context.hierarchy.get_transform(p_idx, p_type);
            self.relative_transform = FRigVMFunctionMathTransformOps::make_relative(&c_xf, &p_xf);
        } else {
            self.relative_transform = c_xf;
        }
    }
}
