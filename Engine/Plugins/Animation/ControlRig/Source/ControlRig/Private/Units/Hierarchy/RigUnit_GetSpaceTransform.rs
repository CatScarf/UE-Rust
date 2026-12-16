use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Reads a null/space element's current transform matching UE 6 FRigUnit_GetSpaceTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetSpaceTransform {
    pub space: String,
    pub space_type: ETransformSpaceMode,
    pub transform: FTransform,
    pub cached_space_index: FCachedRigElement,
}

impl Default for FRigUnitGetSpaceTransform {
    /// Initialize reading in GlobalSpace with identity output.
    fn default() -> Self {
        Self {
            space: String::new(),
            space_type: ETransformSpaceMode::GlobalSpace,
            transform: FTransform::identity(),
            cached_space_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetSpaceTransform {
    /// Fetch `space` null element's transform from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.space.clone(), ERigElementType::Null);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            self.transform = FTransform::identity();
            return;
        };
        let xf_type = match self.space_type {
            ETransformSpaceMode::LocalSpace => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        self.transform = context.hierarchy.get_transform(idx, xf_type);
    }
}
