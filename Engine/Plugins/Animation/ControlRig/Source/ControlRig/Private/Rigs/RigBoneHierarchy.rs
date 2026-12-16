use crate::rig_hierarchy_defines::{ERigBoneType, ERigElementType, FRigElementKey};
use ue_core::transform::FTransform;

/// Legacy bone element record matching UE 6 FRigBone.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigBone {
    pub name: String,
    pub index: i32,
    pub parent_name: String,
    pub parent_index: i32,
    pub initial_transform: FTransform,
    pub global_transform: FTransform,
    pub local_transform: FTransform,
    pub dependents: Vec<i32>,
    pub bone_type: ERigBoneType,
}

impl Default for FRigBone {
    /// Construct a default imported bone at identity transform.
    fn default() -> Self {
        Self {
            name: String::new(),
            index: -1,
            parent_name: String::new(),
            parent_index: -1,
            initial_transform: FTransform::identity(),
            global_transform: FTransform::identity(),
            local_transform: FTransform::identity(),
            dependents: Vec::new(),
            bone_type: ERigBoneType::Imported,
        }
    }
}

impl FRigBone {
    /// Return this bone's element key.
    pub fn element_key(&self) -> FRigElementKey {
        FRigElementKey::new(self.name.clone(), ERigElementType::Bone)
    }

    /// Return the parent bone's element key.
    pub fn parent_element_key(&self) -> FRigElementKey {
        FRigElementKey::new(self.parent_name.clone(), ERigElementType::Bone)
    }
}

/// Legacy bone hierarchy container matching UE 6 FRigBoneHierarchy.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigBoneHierarchy {
    pub bones: Vec<FRigBone>,
}

impl FRigBoneHierarchy {
    /// Append a bone entry and link its parent index when found.
    pub fn add(
        &mut self,
        name: impl Into<String>,
        parent_name: impl Into<String>,
        bone_type: ERigBoneType,
        initial_transform: FTransform,
        local_transform: FTransform,
        global_transform: FTransform,
    ) -> usize {
        let parent_str = parent_name.into();
        let parent_index = self
            .bones
            .iter()
            .position(|b| b.name.eq_ignore_ascii_case(&parent_str))
            .map_or(-1, |i| i as i32);
        let idx = self.bones.len();
        if parent_index >= 0 {
            self.bones[parent_index as usize]
                .dependents
                .push(idx as i32);
        }
        self.bones.push(FRigBone {
            name: name.into(),
            index: idx as i32,
            parent_name: parent_str,
            parent_index,
            initial_transform,
            global_transform,
            local_transform,
            dependents: Vec::new(),
            bone_type,
        });
        idx
    }

    /// Look up a bone index by case-insensitive name.
    pub fn find_index(&self, name: &str) -> Option<usize> {
        self.bones
            .iter()
            .position(|b| b.name.eq_ignore_ascii_case(name))
    }
}
