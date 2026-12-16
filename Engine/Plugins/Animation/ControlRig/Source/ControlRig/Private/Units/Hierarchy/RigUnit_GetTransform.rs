use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Generic item transform getter supporting initial/current and local/global spaces matching UE 6 FRigUnit_GetTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetTransform {
    pub item: FRigElementKey,
    pub space: ETransformSpaceMode,
    pub initial: bool,
    pub transform: FTransform,
    pub cached_index: FCachedRigElement,
}

impl Default for FRigUnitGetTransform {
    /// Initialize reading current global transform with identity output.
    fn default() -> Self {
        Self {
            item: FRigElementKey::default(),
            space: ETransformSpaceMode::GlobalSpace,
            initial: false,
            transform: FTransform::identity(),
            cached_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetTransform {
    /// Read `item`'s transform from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let Some(idx) = context.hierarchy.index_of(&self.item) else {
            self.transform = FTransform::identity();
            return;
        };
        let xf_type = match (self.initial, self.space) {
            (true, ETransformSpaceMode::LocalSpace) => ERigTransformType::InitialLocal,
            (true, _) => ERigTransformType::InitialGlobal,
            (false, ETransformSpaceMode::LocalSpace) => ERigTransformType::CurrentLocal,
            (false, _) => ERigTransformType::CurrentGlobal,
        };
        self.transform = context.hierarchy.get_transform(idx, xf_type);
    }
}
