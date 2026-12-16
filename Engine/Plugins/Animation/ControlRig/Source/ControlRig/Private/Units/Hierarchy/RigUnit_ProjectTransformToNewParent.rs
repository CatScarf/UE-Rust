use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Projects `child` relative to `old_parent` onto `new_parent` matching UE 6 FRigUnit_ProjectTransformToNewParent.
#[derive(Debug, Clone)]
pub struct FRigUnitProjectTransformToNewParent {
    pub child: FRigElementKey,
    pub child_initial: bool,
    pub old_parent: FRigElementKey,
    pub old_parent_initial: bool,
    pub new_parent: FRigElementKey,
    pub new_parent_initial: bool,
    pub transform: FTransform,
    pub cached_child: FCachedRigElement,
    pub cached_old_parent: FCachedRigElement,
    pub cached_new_parent: FCachedRigElement,
}

impl Default for FRigUnitProjectTransformToNewParent {
    /// Initialize with UE 6 default initial flags (`child=true`, `old_parent=true`, `new_parent=false`).
    fn default() -> Self {
        Self {
            child: FRigElementKey::default(),
            child_initial: true,
            old_parent: FRigElementKey::default(),
            old_parent_initial: true,
            new_parent: FRigElementKey::default(),
            new_parent_initial: false,
            transform: FTransform::identity(),
            cached_child: FCachedRigElement::default(),
            cached_old_parent: FCachedRigElement::default(),
            cached_new_parent: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitProjectTransformToNewParent {
    /// Compute `Relative(child, old_parent) * new_parent`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let (Some(c_idx), Some(op_idx), Some(np_idx)) = (
            context.hierarchy.index_of(&self.child),
            context.hierarchy.index_of(&self.old_parent),
            context.hierarchy.index_of(&self.new_parent),
        ) else {
            self.transform = FTransform::identity();
            return;
        };
        let c_xf = context.hierarchy.get_transform(
            c_idx,
            if self.child_initial {
                ERigTransformType::InitialGlobal
            } else {
                ERigTransformType::CurrentGlobal
            },
        );
        let op_xf = context.hierarchy.get_transform(
            op_idx,
            if self.old_parent_initial {
                ERigTransformType::InitialGlobal
            } else {
                ERigTransformType::CurrentGlobal
            },
        );
        let np_xf = context.hierarchy.get_transform(
            np_idx,
            if self.new_parent_initial {
                ERigTransformType::InitialGlobal
            } else {
                ERigTransformType::CurrentGlobal
            },
        );
        let rel = FRigVMFunctionMathTransformOps::make_relative(&c_xf, &op_xf);
        self.transform = FRigVMFunctionMathTransformOps::mul(&rel, &np_xf);
    }
}
