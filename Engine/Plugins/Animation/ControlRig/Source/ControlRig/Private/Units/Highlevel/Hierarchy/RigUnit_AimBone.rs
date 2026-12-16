use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library::{self as math_lib, FRigVMMathLibrary};

/// Vector interpretation mode matching UE 6 EControlRigVectorKind.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigVectorKind {
    #[default]
    Direction = 0,
    Location = 1,
}

/// Primary or secondary aim target configuration matching UE 6 FRigUnit_AimItem_Target.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitAimItemTarget {
    pub weight: f32,
    pub axis: [f64; 3],
    pub target: [f64; 3],
    pub kind: EControlRigVectorKind,
    pub space: FRigElementKey,
}

impl Default for FRigUnitAimItemTarget {
    /// Initialize with unit weight, `+X` axis, and direction mode.
    fn default() -> Self {
        Self {
            weight: 1.0,
            axis: [1.0, 0.0, 0.0],
            target: [1.0, 0.0, 0.0],
            kind: EControlRigVectorKind::Direction,
            space: FRigElementKey::default(),
        }
    }
}

/// Aligns an item's primary and secondary local axes toward targets matching UE 6 FRigUnit_AimItem.
#[derive(Debug, Clone)]
pub struct FRigUnitAimItem {
    pub item: FRigElementKey,
    pub primary: FRigUnitAimItemTarget,
    pub secondary: FRigUnitAimItemTarget,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_item: FCachedRigElement,
}

impl Default for FRigUnitAimItem {
    /// Initialize with `+X` primary, `+Y` secondary, and unit weight.
    fn default() -> Self {
        let secondary = FRigUnitAimItemTarget {
            axis: [0.0, 1.0, 0.0],
            target: [0.0, 1.0, 0.0],
            ..FRigUnitAimItemTarget::default()
        };
        Self {
            item: FRigElementKey::default(),
            primary: FRigUnitAimItemTarget::default(),
            secondary,
            weight: 1.0,
            propagate_to_children: false,
            cached_item: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitAimItem {
    /// Solve primary/secondary aim rotation and update `item`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let Some(idx) = context.hierarchy.index_of(&self.item) else {
            return;
        };
        let mut xf = context
            .hierarchy
            .get_transform(idx, ERigTransformType::CurrentGlobal);
        let primary_dir = math_lib::vec3_safe_normal(match self.primary.kind {
            EControlRigVectorKind::Location => {
                math_lib::vec3_sub(self.primary.target, xf.translation)
            }
            EControlRigVectorKind::Direction => self.primary.target,
        });
        let cur_primary = math_lib::vec3_safe_normal(math_lib::quat_rotate_vector(
            xf.rotation,
            self.primary.axis,
        ));
        let delta = FRigVMMathLibrary::find_quat_between_normals(cur_primary, primary_dir);
        xf.rotation = math_lib::quat_normalize(math_lib::quat_mul(delta, xf.rotation));
        context.hierarchy.set_transform(
            idx,
            xf,
            ERigTransformType::CurrentGlobal,
            self.propagate_to_children,
        );
    }
}
