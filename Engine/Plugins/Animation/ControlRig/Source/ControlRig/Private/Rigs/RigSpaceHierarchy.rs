use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use ue_core::transform::FTransform;

/// Attachment mode for a legacy rig space matching UE 6 ERigSpaceType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigSpaceType {
    #[default]
    Global,
    Bone,
    Control,
    Space,
}

/// Legacy space/null element record matching UE 6 FRigSpace.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigSpace {
    pub name: String,
    pub index: i32,
    pub space_type: ERigSpaceType,
    pub parent_name: String,
    pub parent_index: i32,
    pub initial_transform: FTransform,
    pub local_transform: FTransform,
}

impl Default for FRigSpace {
    /// Construct a default global space at identity transform.
    fn default() -> Self {
        Self {
            name: String::new(),
            index: -1,
            space_type: ERigSpaceType::Global,
            parent_name: String::new(),
            parent_index: -1,
            initial_transform: FTransform::identity(),
            local_transform: FTransform::identity(),
        }
    }
}

impl FRigSpace {
    /// Return the parent element key corresponding to `space_type`.
    pub fn parent_element_key(&self) -> FRigElementKey {
        match self.space_type {
            ERigSpaceType::Bone => {
                FRigElementKey::new(self.parent_name.clone(), ERigElementType::Bone)
            }
            ERigSpaceType::Control => {
                FRigElementKey::new(self.parent_name.clone(), ERigElementType::Control)
            }
            ERigSpaceType::Space => {
                FRigElementKey::new(self.parent_name.clone(), ERigElementType::Null)
            }
            ERigSpaceType::Global => FRigElementKey::default(),
        }
    }
}

/// Legacy space hierarchy container matching UE 6 FRigSpaceHierarchy.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigSpaceHierarchy {
    pub spaces: Vec<FRigSpace>,
}

impl FRigSpaceHierarchy {
    /// Append a new space entry and return its index.
    pub fn add(
        &mut self,
        name: impl Into<String>,
        space_type: ERigSpaceType,
        parent_name: impl Into<String>,
        transform: FTransform,
    ) -> usize {
        let idx = self.spaces.len();
        self.spaces.push(FRigSpace {
            name: name.into(),
            index: idx as i32,
            space_type,
            parent_name: parent_name.into(),
            parent_index: -1,
            initial_transform: transform,
            local_transform: transform,
        });
        idx
    }
}
