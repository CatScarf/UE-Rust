use crate::rig_bone_hierarchy::FRigBoneHierarchy;
use crate::rig_control_hierarchy::FRigControlHierarchy;
use crate::rig_curve_container::FRigCurveContainer;
use crate::rig_space_hierarchy::FRigSpaceHierarchy;

/// Composite legacy hierarchy container matching UE 6 FRigHierarchyContainer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigHierarchyContainer {
    pub bone_hierarchy: FRigBoneHierarchy,
    pub space_hierarchy: FRigSpaceHierarchy,
    pub control_hierarchy: FRigControlHierarchy,
    pub curve_container: FRigCurveContainer,
}

impl FRigHierarchyContainer {
    /// Return total number of elements across bones, spaces, controls, and curves.
    pub fn total_elements(&self) -> usize {
        self.bone_hierarchy.bones.len()
            + self.space_hierarchy.spaces.len()
            + self.control_hierarchy.controls.len()
            + self.curve_container.curves.len()
    }
}

/// Backwards-compatibility placeholder matching UE 6 FRigHierarchyRef.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigHierarchyRef;
