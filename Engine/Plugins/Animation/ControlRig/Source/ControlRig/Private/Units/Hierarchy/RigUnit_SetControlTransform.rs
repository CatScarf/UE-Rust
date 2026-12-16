use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FTransform;

/// Sets a control element's current transform matching UE 6 FRigUnit_SetControlTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitSetControlTransform {
    pub control: String,
    pub weight: f32,
    pub transform: FTransform,
    pub space: ETransformSpaceMode,
    pub cached_control_index: FCachedRigElement,
}

impl Default for FRigUnitSetControlTransform {
    /// Initialize with LocalSpace, unit weight, and identity transform.
    fn default() -> Self {
        Self {
            control: String::new(),
            weight: 1.0,
            transform: FTransform::identity(),
            space: ETransformSpaceMode::LocalSpace,
            cached_control_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetControlTransform {
    /// Write `transform` onto `control` in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let key = FRigElementKey::new(self.control.clone(), ERigElementType::Control);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        context
            .hierarchy
            .set_transform(idx, self.transform, xf_type, true);
    }
}
