use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_elements::FRigElementPayload;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_variant::FRigVMLinearColor;

/// Updates a control element's viewport shape color matching UE 6 FRigUnit_SetControlColor.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSetControlColor {
    pub control: String,
    pub color: FRigVMLinearColor,
    pub cached_control_index: FCachedRigElement,
}

impl FRigUnit for FRigUnitSetControlColor {
    /// Write `color` onto `control`'s settings inside `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.control.clone(), ERigElementType::Control);
        if let Some(idx) = context.hierarchy.index_of(&key)
            && let Some(elem) = context.hierarchy.topology.elements.get_mut(idx)
            && let FRigElementPayload::Control { settings, .. } = &mut elem.payload
        {
            settings.shape_color = self.color;
        }
    }
}
