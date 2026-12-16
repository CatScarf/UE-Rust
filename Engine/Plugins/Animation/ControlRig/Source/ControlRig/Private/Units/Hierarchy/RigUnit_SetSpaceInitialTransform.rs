use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FTransform;

/// Sets a null/space element's initial transform matching UE 6 FRigUnit_SetSpaceInitialTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitSetSpaceInitialTransform {
    pub space_name: String,
    pub transform: FTransform,
    pub result: FTransform,
    pub space_type: ETransformSpaceMode,
    pub cached_space_index: FCachedRigElement,
}

impl Default for FRigUnitSetSpaceInitialTransform {
    /// Initialize setting initial transform in GlobalSpace.
    fn default() -> Self {
        Self {
            space_name: String::new(),
            transform: FTransform::identity(),
            result: FTransform::identity(),
            space_type: ETransformSpaceMode::GlobalSpace,
            cached_space_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetSpaceInitialTransform {
    /// Write `transform` into `space_name`'s initial transform layer.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.space_name.clone(), ERigElementType::Null);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let xf_type = match self.space_type {
            ETransformSpaceMode::LocalSpace => ERigTransformType::InitialLocal,
            _ => ERigTransformType::InitialGlobal,
        };
        context
            .hierarchy
            .set_transform(idx, self.transform, xf_type, false);
        self.result = self.transform;
    }
}
