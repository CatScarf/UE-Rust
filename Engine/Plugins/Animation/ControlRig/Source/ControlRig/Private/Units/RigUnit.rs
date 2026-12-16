use crate::rig_hierarchy_defines::{ERigControlType, FRigElementKey};
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Viewport direct manipulation target descriptor matching UE 6 FRigDirectManipulationTarget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigDirectManipulationTarget {
    pub name: String,
    pub control_type: ERigControlType,
}

impl Default for FRigDirectManipulationTarget {
    /// Initialize with EulerTransform control type matching UE 6 default.
    fn default() -> Self {
        Self {
            name: String::new(),
            control_type: ERigControlType::EulerTransform,
        }
    }
}

/// Core trait implemented by ControlRig pure and mutable units matching UE 6 FRigUnit / FRigUnitMutable.
pub trait FRigUnit {
    /// Return the static method name (`"Execute"`) used by RigVM dispatch.
    fn method_name() -> &'static str
    where
        Self: Sized,
    {
        "Execute"
    }

    /// Execute this unit against `context`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext);

    /// Determine the reference space key for an editor pin path.
    fn determine_space_for_pin(&self, _pin_path: &str) -> FRigElementKey {
        FRigElementKey::default()
    }

    /// Determine the offset transform for an editor pin path.
    fn determine_offset_transform_for_pin(&self, _pin_path: &str) -> FTransform {
        FTransform::identity()
    }
}

/// High-level rig unit base marker matching UE 6 FRigUnit_HighlevelBase / FRigUnit_HighlevelBaseMutable.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigUnitHighlevelBase;
