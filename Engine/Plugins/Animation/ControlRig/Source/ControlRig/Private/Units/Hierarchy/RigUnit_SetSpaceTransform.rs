use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FTransform;

/// Sets a null/space element's current transform matching UE 6 FRigUnit_SetSpaceTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitSetSpaceTransform {
    pub space: String,
    pub weight: f32,
    pub transform: FTransform,
    pub space_type: ETransformSpaceMode,
    pub cached_space_index: FCachedRigElement,
}

impl Default for FRigUnitSetSpaceTransform {
    /// Initialize with GlobalSpace, unit weight, and identity transform.
    fn default() -> Self {
        Self {
            space: String::new(),
            weight: 1.0,
            transform: FTransform::identity(),
            space_type: ETransformSpaceMode::GlobalSpace,
            cached_space_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetSpaceTransform {
    /// Write `transform` onto `space` in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let key = FRigElementKey::new(self.space.clone(), ERigElementType::Null);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let xf_type = match self.space_type {
            ETransformSpaceMode::LocalSpace => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        context
            .hierarchy
            .set_transform(idx, self.transform, xf_type, true);
    }
}
