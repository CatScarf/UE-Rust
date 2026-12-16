use crate::control_rig_math_library::FControlRigMathLibrary;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_aim_bone::EControlRigVectorKind;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Analytical two-bone IK solver unit matching UE 6 FRigUnit_TwoBoneIKSimplePerItem.
#[derive(Debug, Clone)]
pub struct FRigUnitTwoBoneIKSimplePerItem {
    pub item_a: FRigElementKey,
    pub item_b: FRigElementKey,
    pub effector_item: FRigElementKey,
    pub effector: FTransform,
    pub primary_axis: [f64; 3],
    pub secondary_axis: [f64; 3],
    pub secondary_axis_weight: f32,
    pub pole_vector: [f64; 3],
    pub pole_vector_kind: EControlRigVectorKind,
    pub pole_vector_space: FRigElementKey,
    pub enable_stretch: bool,
    pub stretch_start_ratio: f32,
    pub stretch_maximum_ratio: f32,
    pub weight: f32,
    pub item_a_length: f32,
    pub item_b_length: f32,
    pub propagate_to_children: bool,
    pub cached_item_a: FCachedRigElement,
    pub cached_item_b: FCachedRigElement,
    pub cached_effector_item: FCachedRigElement,
}

impl Default for FRigUnitTwoBoneIKSimplePerItem {
    /// Initialize with UE 6 default axes, pole vector `+Z`, and stretch ratio `[0.75, 1.25]`.
    fn default() -> Self {
        Self {
            item_a: FRigElementKey::default(),
            item_b: FRigElementKey::default(),
            effector_item: FRigElementKey::default(),
            effector: FTransform::identity(),
            primary_axis: [1.0, 0.0, 0.0],
            secondary_axis: [0.0, 1.0, 0.0],
            secondary_axis_weight: 1.0,
            pole_vector: [0.0, 0.0, 1.0],
            pole_vector_kind: EControlRigVectorKind::Direction,
            pole_vector_space: FRigElementKey::default(),
            enable_stretch: false,
            stretch_start_ratio: 0.75,
            stretch_maximum_ratio: 1.25,
            weight: 1.0,
            item_a_length: 0.0,
            item_b_length: 0.0,
            propagate_to_children: true,
            cached_item_a: FCachedRigElement::default(),
            cached_item_b: FCachedRigElement::default(),
            cached_effector_item: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitTwoBoneIKSimplePerItem {
    /// Solve two-bone IK on `(item_a, item_b, effector_item)` using FControlRigMathLibrary::solve_basic_two_bone_ik.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let (Some(idx_a), Some(idx_b)) = (
            context.hierarchy.index_of(&self.item_a),
            context.hierarchy.index_of(&self.item_b),
        ) else {
            return;
        };
        let mut xf_a = context
            .hierarchy
            .get_transform(idx_a, ERigTransformType::CurrentGlobal);
        let mut xf_b = context
            .hierarchy
            .get_transform(idx_b, ERigTransformType::CurrentGlobal);
        let eff_idx = context.hierarchy.index_of(&self.effector_item);
        let mut xf_eff = self.effector;
        let len_a = if self.item_a_length > 1.0e-4 {
            self.item_a_length
        } else {
            math_lib::vec3_len(math_lib::vec3_sub(xf_b.translation, xf_a.translation)) as f32
        };
        let len_b = if self.item_b_length > 1.0e-4 {
            self.item_b_length
        } else if let Some(ei) = eff_idx {
            let cur_e = context
                .hierarchy
                .get_transform(ei, ERigTransformType::CurrentGlobal);
            math_lib::vec3_len(math_lib::vec3_sub(cur_e.translation, xf_b.translation)) as f32
        } else {
            len_a
        };
        let pole = match self.pole_vector_kind {
            EControlRigVectorKind::Direction => {
                math_lib::vec3_add(xf_a.translation, self.pole_vector)
            }
            EControlRigVectorKind::Location => self.pole_vector,
        };
        FControlRigMathLibrary::solve_basic_two_bone_ik(
            &mut xf_a,
            &mut xf_b,
            &mut xf_eff,
            pole,
            self.primary_axis,
            self.secondary_axis,
            self.secondary_axis_weight,
            len_a,
            len_b,
            self.enable_stretch,
            self.stretch_start_ratio,
            self.stretch_maximum_ratio,
        );
        context
            .hierarchy
            .set_transform(idx_a, xf_a, ERigTransformType::CurrentGlobal, false);
        context.hierarchy.set_transform(
            idx_b,
            xf_b,
            ERigTransformType::CurrentGlobal,
            self.propagate_to_children && eff_idx.is_none(),
        );
        if let Some(ei) = eff_idx {
            context.hierarchy.set_transform(
                ei,
                xf_eff,
                ERigTransformType::CurrentGlobal,
                self.propagate_to_children,
            );
        }
    }
}
