use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Reads a control's initial transform matching UE 6 FRigUnit_GetControlInitialTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetControlInitialTransform {
    pub control: String,
    pub space: ETransformSpaceMode,
    pub transform: FTransform,
    pub cached_control_index: FCachedRigElement,
}

impl Default for FRigUnitGetControlInitialTransform {
    /// Initialize reading in GlobalSpace with identity output.
    fn default() -> Self {
        Self {
            control: String::new(),
            space: ETransformSpaceMode::GlobalSpace,
            transform: FTransform::identity(),
            cached_control_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetControlInitialTransform {
    /// Fetch `control`'s initial local or global transform from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.control.clone(), ERigElementType::Control);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            self.transform = FTransform::identity();
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::InitialLocal,
            _ => ERigTransformType::InitialGlobal,
        };
        self.transform = context.hierarchy.get_transform(idx, xf_type);
    }
}
