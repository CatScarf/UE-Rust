use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use rig_vm::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Single transform constraint entry matching UE 6 FTransformConstraint.
#[derive(Debug, Clone, PartialEq)]
pub struct FAnimationTransformConstraint {
    pub source_node: String,
    pub target_node: String,
    pub weight: f32,
    pub maintain_offset: bool,
}

impl Default for FAnimationTransformConstraint {
    /// Construct a full-weight offset-maintaining constraint.
    fn default() -> Self {
        Self {
            source_node: String::new(),
            target_node: String::new(),
            weight: 1.0,
            maintain_offset: true,
        }
    }
}

/// Per-node constraint and relative transform data matching UE 6 FConstraintNodeData.
#[derive(Debug, Clone, PartialEq)]
pub struct FConstraintNodeData {
    pub relative_parent: FTransform,
    pub constraint_offset: FTransform,
    pub linked_node: String,
    constraints: Vec<FAnimationTransformConstraint>,
}

impl Default for FConstraintNodeData {
    /// Construct identity node constraint data.
    fn default() -> Self {
        Self {
            relative_parent: FTransform::identity(),
            constraint_offset: FTransform::identity(),
            linked_node: String::new(),
            constraints: Vec::new(),
        }
    }
}

impl FConstraintNodeData {
    /// Return all constraints attached to this node.
    pub fn constraints(&self) -> &[FAnimationTransformConstraint] {
        &self.constraints
    }

    /// Find a constraint targeting `target_node`.
    pub fn find_constraint(&self, target_node: &str) -> Option<&FAnimationTransformConstraint> {
        self.constraints
            .iter()
            .find(|c| c.target_node.eq_ignore_ascii_case(target_node))
    }

    /// Add or replace a constraint targeting the same node.
    pub fn add_constraint(&mut self, constraint: FAnimationTransformConstraint) {
        if let Some(existing) = self
            .constraints
            .iter_mut()
            .find(|c| c.target_node.eq_ignore_ascii_case(&constraint.target_node))
        {
            *existing = constraint;
        } else {
            self.constraints.push(constraint);
        }
    }

    /// Remove any constraint targeting `target_node`.
    pub fn delete_constraint(&mut self, target_node: &str) {
        self.constraints
            .retain(|c| !c.target_node.eq_ignore_ascii_case(target_node));
    }

    /// Return true when at least one constraint is attached.
    pub fn has_constraint(&self) -> bool {
        !self.constraints.is_empty()
    }
}

/// Node hierarchy pairing global transforms with constraint node data matching UE 6 FAnimationHierarchy.
#[derive(Debug, Default, Clone)]
pub struct FAnimationHierarchy {
    pub names: Vec<String>,
    pub parents: Vec<Option<usize>>,
    pub global_transforms: Vec<FTransform>,
    pub user_data: Vec<FConstraintNodeData>,
}

impl FAnimationHierarchy {
    /// Add a named node with optional parent index and initial global transform.
    pub fn add_node(
        &mut self,
        name: impl Into<String>,
        parent: Option<usize>,
        global_transform: FTransform,
    ) -> usize {
        let idx = self.names.len();
        let local = if let Some(p) = parent
            && let Some(parent_global) = self.global_transforms.get(p)
        {
            math_lib::transform_get_relative(&global_transform, parent_global)
        } else {
            global_transform
        };
        self.names.push(name.into());
        self.parents.push(parent);
        self.global_transforms.push(global_transform);
        self.user_data.push(FConstraintNodeData {
            relative_parent: local,
            ..FConstraintNodeData::default()
        });
        idx
    }

    /// Set a node's local transform and recompute its normalized global transform.
    pub fn set_local_transform(&mut self, index: usize, local: FTransform) {
        if index >= self.user_data.len() {
            return;
        }
        self.user_data[index].relative_parent = local;
        let mut global = if let Some(parent) = self.parents[index]
            && let Some(parent_global) = self.global_transforms.get(parent)
        {
            FRigVMFunctionMathTransformOps::mul(&local, parent_global)
        } else {
            local
        };
        global.rotation = math_lib::quat_normalize(global.rotation);
        self.global_transforms[index] = global;
    }

    /// Set a node's global transform and recompute its normalized local transform.
    pub fn set_global_transform(&mut self, index: usize, global: FTransform) {
        if index >= self.global_transforms.len() {
            return;
        }
        self.global_transforms[index] = global;
        let mut local = if let Some(parent) = self.parents[index]
            && let Some(parent_global) = self.global_transforms.get(parent)
        {
            math_lib::transform_get_relative(&global, parent_global)
        } else {
            global
        };
        local.rotation = math_lib::quat_normalize(local.rotation);
        self.user_data[index].relative_parent = local;
    }
}
