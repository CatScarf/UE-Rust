use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::{EControlRigInteractionType, FControlRigExecuteContext};

/// Queries whether the user is currently interacting with the rig in the viewport matching UE 6 FRigUnit_IsInteracting.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitIsInteracting {
    pub is_interacting: bool,
    pub is_translating: bool,
    pub is_rotating: bool,
    pub is_scaling: bool,
    pub items: Vec<FRigElementKey>,
}

impl FRigUnit for FRigUnitIsInteracting {
    /// Populate interaction flags and interacted element keys from `context.unit_context`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let bits = context.unit_context.interaction_type;
        self.is_interacting = bits != EControlRigInteractionType::None as u8;
        self.is_translating = (bits & EControlRigInteractionType::Translate as u8) != 0;
        self.is_rotating = (bits & EControlRigInteractionType::Rotate as u8) != 0;
        self.is_scaling = (bits & EControlRigInteractionType::Scale as u8) != 0;
        self.items = context.unit_context.elements_being_interacted.clone();
    }
}
