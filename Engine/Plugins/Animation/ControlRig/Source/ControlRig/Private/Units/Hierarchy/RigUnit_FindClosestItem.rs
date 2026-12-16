use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Returns the item closest in global space to `point` matching UE 6 FRigUnit_FindClosestItem.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitFindClosestItem {
    pub items: Vec<FRigElementKey>,
    pub point: [f64; 3],
    pub item: FRigElementKey,
    pub cached_items: Vec<FCachedRigElement>,
}

impl FRigUnit for FRigUnitFindClosestItem {
    /// Scan `items` and select the key minimizing squared global distance to `point`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.item = FRigElementKey::default();
        let mut best_dist_sq = f64::MAX;
        for key in &self.items {
            let Some(idx) = context.hierarchy.index_of(key) else {
                continue;
            };
            let pos = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentGlobal)
                .translation;
            let dx = pos[0] - self.point[0];
            let dy = pos[1] - self.point[1];
            let dz = pos[2] - self.point[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 < best_dist_sq {
                best_dist_sq = d2;
                self.item = key.clone();
            }
        }
    }
}
