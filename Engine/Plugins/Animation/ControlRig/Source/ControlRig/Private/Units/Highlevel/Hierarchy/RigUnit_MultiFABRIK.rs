use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::rig_unit_fabrik::FRigUnitFABRIKItemArray;
use ue_core::transform::FTransform;

/// Single effector target for multi-branch FABRIK matching UE 6 FRigUnit_MultiFABRIK_EndEffector.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitMultiFABRIKEndEffector {
    pub bone: String,
    pub location: [f64; 3],
}

impl Default for FRigUnitMultiFABRIKEndEffector {
    /// Initialize with empty bone name and origin location.
    fn default() -> Self {
        Self {
            bone: String::new(),
            location: [0.0; 3],
        }
    }
}

/// Multi-effector FABRIK solver matching UE 6 FRigUnit_MultiFABRIK.
#[derive(Debug, Clone)]
pub struct FRigUnitMultiFABRIK {
    pub root_bone: String,
    pub effectors: Vec<FRigUnitMultiFABRIKEndEffector>,
    pub precision: f32,
    pub propagate_to_children: bool,
    pub max_iterations: i32,
}

impl Default for FRigUnitMultiFABRIK {
    /// Initialize with precision `1.0`, `10` max iterations, and child propagation enabled.
    fn default() -> Self {
        Self {
            root_bone: String::new(),
            effectors: Vec::new(),
            precision: 1.0,
            propagate_to_children: true,
            max_iterations: 10,
        }
    }
}

impl FRigUnit for FRigUnitMultiFABRIK {
    /// Solve each root-to-effector subchain sequentially via FRigUnitFABRIKItemArray.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let root_key = FRigElementKey::new(self.root_bone.clone(), ERigElementType::Bone);
        let Some(root_idx) = context.hierarchy.index_of(&root_key) else {
            return;
        };
        for eff in &self.effectors {
            let eff_key = FRigElementKey::new(eff.bone.clone(), ERigElementType::Bone);
            let Some(mut cur_idx) = context.hierarchy.index_of(&eff_key) else {
                continue;
            };
            let mut chain = Vec::new();
            let mut guard = 0usize;
            loop {
                if let Some(e) = context.hierarchy.element(cur_idx) {
                    chain.push(e.base.key.clone());
                }
                if cur_idx == root_idx {
                    break;
                }
                let Some(p) = context.hierarchy.first_parent_index(cur_idx) else {
                    chain.clear();
                    break;
                };
                cur_idx = p;
                guard += 1;
                if guard > context.hierarchy.num() {
                    chain.clear();
                    break;
                }
            }
            if chain.len() < 2 {
                continue;
            }
            chain.reverse();
            let mut target_xf = FTransform::identity();
            target_xf.translation = eff.location;
            let mut solver = FRigUnitFABRIKItemArray {
                items: chain,
                effector_transform: target_xf,
                precision: self.precision,
                weight: 1.0,
                propagate_to_children: self.propagate_to_children,
                max_iterations: self.max_iterations,
                set_effector_transform: false,
                ..FRigUnitFABRIKItemArray::default()
            };
            solver.execute(context);
        }
    }
}
