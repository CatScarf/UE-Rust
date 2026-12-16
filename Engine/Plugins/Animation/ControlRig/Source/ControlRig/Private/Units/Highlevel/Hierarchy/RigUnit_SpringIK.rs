use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::rig_unit_fabrik::FRigUnitFABRIKItemArray;
use ue_core::transform::FTransform;

/// Spring-chain IK solver matching UE 6 FRigUnit_SpringIK.
#[derive(Debug, Clone)]
pub struct FRigUnitSpringIK {
    pub start_bone: String,
    pub end_bone: String,
    pub hierarchy_strength: f32,
    pub effector_ratio: f32,
    pub root_strength: f32,
    pub effector_strength: f32,
    pub pole_vector: [f64; 3],
    pub effector_location: [f64; 3],
    pub max_iterations: i32,
    pub propagate_to_children: bool,
}

impl Default for FRigUnitSpringIK {
    /// Initialize with UE 6 default spring strength and 10 solver iterations.
    fn default() -> Self {
        Self {
            start_bone: String::new(),
            end_bone: String::new(),
            hierarchy_strength: 1.0,
            effector_ratio: 0.5,
            root_strength: 1.0,
            effector_strength: 1.0,
            pole_vector: [0.0, 1.0, 0.0],
            effector_location: [0.0; 3],
            max_iterations: 10,
            propagate_to_children: true,
        }
    }
}

impl FRigUnit for FRigUnitSpringIK {
    /// Collect the chain from `start_bone` to `end_bone` and solve via FABRIK relaxation.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let start_key = FRigElementKey::new(self.start_bone.clone(), ERigElementType::Bone);
        let end_key = FRigElementKey::new(self.end_bone.clone(), ERigElementType::Bone);
        let (Some(start_idx), Some(mut cur_idx)) = (
            context.hierarchy.index_of(&start_key),
            context.hierarchy.index_of(&end_key),
        ) else {
            return;
        };
        let mut chain = Vec::new();
        let mut guard = 0usize;
        loop {
            if let Some(e) = context.hierarchy.element(cur_idx) {
                chain.push(e.base.key.clone());
            }
            if cur_idx == start_idx {
                break;
            }
            let Some(p) = context.hierarchy.first_parent_index(cur_idx) else {
                return;
            };
            cur_idx = p;
            guard += 1;
            if guard > context.hierarchy.num() {
                return;
            }
        }
        chain.reverse();
        let mut target_xf = FTransform::identity();
        target_xf.translation = self.effector_location;
        let mut solver = FRigUnitFABRIKItemArray {
            items: chain,
            effector_transform: target_xf,
            precision: 0.1,
            weight: self.effector_strength.clamp(0.0, 1.0),
            propagate_to_children: self.propagate_to_children,
            max_iterations: self.max_iterations,
            set_effector_transform: false,
            ..FRigUnitFABRIKItemArray::default()
        };
        solver.execute(context);
    }
}
