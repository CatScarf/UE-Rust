use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FTransform;

/// Updates a control element's initial offset transform matching UE 6 FRigUnit_SetControlOffset.
#[derive(Debug, Clone)]
pub struct FRigUnitSetControlOffset {
    pub control: String,
    pub offset: FTransform,
    pub space: ETransformSpaceMode,
    pub cached_control_index: FCachedRigElement,
}

impl Default for FRigUnitSetControlOffset {
    /// Initialize with identity offset in GlobalSpace.
    fn default() -> Self {
        Self {
            control: String::new(),
            offset: FTransform::identity(),
            space: ETransformSpaceMode::GlobalSpace,
            cached_control_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetControlOffset {
    /// Write `offset` into `control`'s initial transform layer.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.control.clone(), ERigElementType::Control);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::InitialLocal,
            _ => ERigTransformType::InitialGlobal,
        };
        context
            .hierarchy
            .set_transform(idx, self.offset, xf_type, false);
    }
}
