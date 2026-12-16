use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Reads a control's offset transform matching UE 6 FRigUnit_GetControlOffset.
#[derive(Debug, Clone)]
pub struct FRigUnitGetControlOffset {
    pub control: String,
    pub space: ETransformSpaceMode,
    pub offset: FTransform,
    pub cached_control_index: FCachedRigElement,
}

impl Default for FRigUnitGetControlOffset {
    /// Initialize reading in LocalSpace with identity offset.
    fn default() -> Self {
        Self {
            control: String::new(),
            space: ETransformSpaceMode::LocalSpace,
            offset: FTransform::identity(),
            cached_control_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetControlOffset {
    /// Fetch `control`'s initial offset transform from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.control.clone(), ERigElementType::Control);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            self.offset = FTransform::identity();
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::InitialLocal,
            _ => ERigTransformType::InitialGlobal,
        };
        self.offset = context.hierarchy.get_transform(idx, xf_type);
    }
}
