use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Reads a control's current transform matching UE 6 FRigUnit_GetControlTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetControlTransform {
    pub control: String,
    pub space: ETransformSpaceMode,
    pub transform: FTransform,
    pub minimum: FTransform,
    pub maximum: FTransform,
    pub cached_control_index: FCachedRigElement,
}

impl Default for FRigUnitGetControlTransform {
    /// Initialize reading in LocalSpace with identity transforms.
    fn default() -> Self {
        Self {
            control: String::new(),
            space: ETransformSpaceMode::LocalSpace,
            transform: FTransform::identity(),
            minimum: FTransform::identity(),
            maximum: FTransform::identity(),
            cached_control_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetControlTransform {
    /// Fetch `control`'s current transform from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.control.clone(), ERigElementType::Control);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            self.transform = FTransform::identity();
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        self.transform = context.hierarchy.get_transform(idx, xf_type);
    }
}
