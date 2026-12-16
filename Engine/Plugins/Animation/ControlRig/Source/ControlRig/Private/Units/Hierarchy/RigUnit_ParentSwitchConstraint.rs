use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Space-switching parent constraint matching UE 6 FRigUnit_ParentSwitchConstraint / Array.
#[derive(Debug, Clone)]
pub struct FRigUnitParentSwitchConstraintArray {
    pub subject: FRigElementKey,
    pub parent_index: i32,
    pub parents: Vec<FRigElementKey>,
    pub initial_global_transform: FTransform,
    pub weight: f32,
    pub transform: FTransform,
    pub switched: bool,
    pub cached_subject: FCachedRigElement,
    pub cached_parent: FCachedRigElement,
    pub relative_offset: FTransform,
    last_parent_index: i32,
}

impl Default for FRigUnitParentSwitchConstraintArray {
    /// Initialize with weight `1.0`, identity transforms, and uninitialized parent tracking.
    fn default() -> Self {
        Self {
            subject: FRigElementKey::default(),
            parent_index: 0,
            parents: Vec::new(),
            initial_global_transform: FTransform::identity(),
            weight: 1.0,
            transform: FTransform::identity(),
            switched: false,
            cached_subject: FCachedRigElement::default(),
            cached_parent: FCachedRigElement::default(),
            relative_offset: FTransform::identity(),
            last_parent_index: -1,
        }
    }
}

impl FRigUnit for FRigUnitParentSwitchConstraintArray {
    /// Track active parent switch, recompute relative offset on switch, and drive `subject`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.switched = false;
        let Some(sub_idx) = context.hierarchy.index_of(&self.subject) else {
            return;
        };
        let parent_key = if self.parent_index >= 0 {
            self.parents.get(self.parent_index as usize)
        } else {
            None
        };
        let Some(p_idx) = parent_key.and_then(|k| context.hierarchy.index_of(k)) else {
            return;
        };
        let parent_xf = context
            .hierarchy
            .get_transform(p_idx, ERigTransformType::CurrentGlobal);
        if self.last_parent_index != self.parent_index {
            let sub_xf = if self.last_parent_index < 0 {
                self.initial_global_transform
            } else {
                context
                    .hierarchy
                    .get_transform(sub_idx, ERigTransformType::CurrentGlobal)
            };
            self.relative_offset =
                FRigVMFunctionMathTransformOps::make_relative(&sub_xf, &parent_xf);
            self.switched = self.last_parent_index >= 0;
            self.last_parent_index = self.parent_index;
        }
        self.transform = FRigVMFunctionMathTransformOps::mul(&self.relative_offset, &parent_xf);
        if self.weight > 1.0e-6 {
            context.hierarchy.set_transform(
                sub_idx,
                self.transform,
                ERigTransformType::CurrentGlobal,
                true,
            );
        }
    }
}
