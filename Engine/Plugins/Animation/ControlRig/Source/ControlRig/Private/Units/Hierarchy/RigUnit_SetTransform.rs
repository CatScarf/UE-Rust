use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FTransform;

/// Generic item transform setter supporting initial/current and local/global spaces matching UE 6 FRigUnit_SetTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitSetTransform {
    pub item: FRigElementKey,
    pub space: ETransformSpaceMode,
    pub initial: bool,
    pub value: FTransform,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_index: FCachedRigElement,
}

impl Default for FRigUnitSetTransform {
    /// Initialize with GlobalSpace, unit weight, and identity transform.
    fn default() -> Self {
        Self {
            item: FRigElementKey::default(),
            space: ETransformSpaceMode::GlobalSpace,
            initial: false,
            value: FTransform::identity(),
            weight: 1.0,
            propagate_to_children: false,
            cached_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetTransform {
    /// Write `value` into `item`'s initial or current transform slot.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let Some(idx) = context.hierarchy.index_of(&self.item) else {
            return;
        };
        let xf_type = match (self.initial, self.space) {
            (true, ETransformSpaceMode::LocalSpace) => ERigTransformType::InitialLocal,
            (true, _) => ERigTransformType::InitialGlobal,
            (false, ETransformSpaceMode::LocalSpace) => ERigTransformType::CurrentLocal,
            (false, _) => ERigTransformType::CurrentGlobal,
        };
        context
            .hierarchy
            .set_transform(idx, self.value, xf_type, self.propagate_to_children);
    }
}
