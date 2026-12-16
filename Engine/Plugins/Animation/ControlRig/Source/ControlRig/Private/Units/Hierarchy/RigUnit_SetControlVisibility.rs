use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_elements::FRigElementPayload;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Queries or mutates a control's shape visibility matching UE 6 FRigUnit_SetControlVisibility.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSetControlVisibility {
    pub item: FRigElementKey,
    pub pattern: String,
    pub visible: bool,
    pub cached_control_indices: Vec<FCachedRigElement>,
}

impl FRigUnit for FRigUnitSetControlVisibility {
    /// Set `shape_visible` on `item` or any control matching `pattern`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.item.is_valid()
            && let Some(idx) = context.hierarchy.index_of(&self.item)
            && let Some(elem) = context.hierarchy.topology.elements.get_mut(idx)
            && let FRigElementPayload::Control { settings, .. } = &mut elem.payload
        {
            settings.shape_visible = self.visible;
            return;
        }
        if !self.pattern.is_empty() {
            for elem in &mut context.hierarchy.topology.elements {
                if elem.base.key.name.contains(&self.pattern)
                    && let FRigElementPayload::Control { settings, .. } = &mut elem.payload
                {
                    settings.shape_visible = self.visible;
                }
            }
        }
    }
}
