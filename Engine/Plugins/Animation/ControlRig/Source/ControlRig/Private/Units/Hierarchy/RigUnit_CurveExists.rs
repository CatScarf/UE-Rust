use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Checks whether a curve element exists in the hierarchy matching UE 6 FRigUnit_CurveExists.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitCurveExists {
    pub curve: String,
    pub exists: bool,
    pub cached_curve_index: FCachedRigElement,
}

impl FRigUnit for FRigUnitCurveExists {
    /// Set `exists` to true if `curve` is registered in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.curve.clone(), ERigElementType::Curve);
        self.exists = context.hierarchy.index_of(&key).is_some();
    }
}
