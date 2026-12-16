use crate::control_rig_pose_mirror_settings::UControlRigPoseMirrorSettings;
use crate::control_rig_pose_mirror_table::{
    FControlRigPoseMirrorContext, FControlRigPoseMirrorTable,
};
use crate::rig_hierarchy_defines::{
    EControlRigContextChannelToKey, ERigControlType, FRigControlValue, FRigElementKey,
};
use rig_vm::rig_vm_math_library as math_lib;
use std::collections::{BTreeMap, BTreeSet};
use ue_core::transform::FTransform;

/// Per-control pose snapshot matching UE 6 FRigControlCopy.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigControlCopy {
    pub name: String,
    pub control_type: ERigControlType,
    pub parent_key: FRigElementKey,
    pub value: FRigControlValue,
    pub offset_transform: FTransform,
    pub parent_transform: FTransform,
    pub local_transform: FTransform,
    pub global_transform: FTransform,
}

impl Default for FRigControlCopy {
    /// Construct an empty identity control pose snapshot.
    fn default() -> Self {
        Self {
            name: String::new(),
            control_type: ERigControlType::Transform,
            parent_key: FRigElementKey::default(),
            value: FRigControlValue::default(),
            offset_transform: FTransform::identity(),
            parent_transform: FTransform::identity(),
            local_transform: FTransform::identity(),
            global_transform: FTransform::identity(),
        }
    }
}

/// Optional paste filtering and timing context matching UE 6 FControlRigPastePoseContext.
#[derive(Debug, Clone)]
pub struct FControlRigPastePoseContext {
    pub local_time_seconds: f32,
    pub channel_mask: Option<BTreeMap<String, EControlRigContextChannelToKey>>,
    pub selected_controls: Option<BTreeSet<String>>,
    pub suppress_auto_key: bool,
    pub setup_undo: bool,
}

impl Default for FControlRigPastePoseContext {
    /// Construct a default paste context using current time and full channel mask.
    fn default() -> Self {
        Self {
            local_time_seconds: f32::MAX,
            channel_mask: None,
            selected_controls: None,
            suppress_auto_key: false,
            setup_undo: false,
        }
    }
}

/// Per-axis mirror channel flip signs (+1/-1) matching UE 6 FControlRigMirrorChannelSigns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FControlRigMirrorChannelSigns {
    pub translation: [f64; 3],
    pub rotation: [f64; 3],
    pub scale: [f64; 3],
}

impl Default for FControlRigMirrorChannelSigns {
    /// Default all mirror channel signs to +1.
    fn default() -> Self {
        Self {
            translation: [1.0; 3],
            rotation: [1.0; 3],
            scale: [1.0; 3],
        }
    }
}

/// Collection of saved control snapshots with lookup cache matching UE 6 FControlRigControlPose.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FControlRigControlPose {
    pub copy_of_controls: Vec<FRigControlCopy>,
    name_to_index: BTreeMap<String, usize>,
}

impl FControlRigControlPose {
    /// Construct a pose from a vector of control copies and build the lookup cache.
    pub fn from_controls(controls: Vec<FRigControlCopy>) -> Self {
        let mut pose = Self {
            copy_of_controls: controls,
            name_to_index: BTreeMap::new(),
        };
        pose.setup_control_map();
        pose
    }

    /// Rebuild the case-insensitive control-name-to-index cache.
    pub fn setup_control_map(&mut self) {
        self.name_to_index.clear();
        for (idx, copy) in self.copy_of_controls.iter().enumerate() {
            self.name_to_index
                .insert(copy.name.to_ascii_lowercase(), idx);
        }
    }

    /// Look up a control's index using the cache with linear scan fallback if out of date.
    pub fn find_control_index(&self, name: &str) -> Option<usize> {
        let key = name.to_ascii_lowercase();
        if let Some(&idx) = self.name_to_index.get(&key)
            && let Some(copy) = self.copy_of_controls.get(idx)
            && copy.name.eq_ignore_ascii_case(name)
        {
            return Some(idx);
        }
        self.copy_of_controls
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// Return true when this pose stores a snapshot for `name`.
    pub fn contains_name(&self, name: &str) -> bool {
        self.find_control_index(name).is_some()
    }

    /// Rename a control inside this pose, returning false if missing or colliding.
    pub fn replace_control_name(&mut self, current_name: &str, new_name: &str) -> bool {
        if new_name.is_empty() || self.contains_name(new_name) {
            return false;
        }
        let Some(idx) = self.find_control_index(current_name) else {
            return false;
        };
        self.copy_of_controls[idx].name = new_name.to_string();
        self.setup_control_map();
        true
    }

    /// Return the ordered list of control names stored in this pose.
    pub fn control_names(&self) -> Vec<String> {
        self.copy_of_controls
            .iter()
            .map(|c| c.name.clone())
            .collect()
    }

    /// Blend local transforms between an initial pose and this target pose by `blend_value`.
    pub fn blend_with_initial(
        &self,
        initial: &Self,
        blend_value: f32,
        mirror_table: Option<&FControlRigPoseMirrorTable>,
        mirror_settings: &UControlRigPoseMirrorSettings,
    ) -> Vec<(String, FTransform)> {
        let t = f64::from(blend_value.clamp(0.0, 1.0));
        let mut out = Vec::with_capacity(self.copy_of_controls.len());
        for target in &self.copy_of_controls {
            let source_name = mirror_table
                .and_then(|mt| mt.matched_name(&target.name))
                .unwrap_or(&target.name);
            let is_matched = mirror_table.is_some_and(|mt| mt.is_matched(&target.name));
            let target_local = if mirror_table.is_some() {
                let ctx = FControlRigPoseMirrorContext {
                    do_local: true,
                    is_matched,
                    ..FControlRigPoseMirrorContext::default()
                };
                FControlRigPoseMirrorTable::get_mirror_transform(
                    &target.global_transform,
                    &target.local_transform,
                    &ctx,
                    mirror_settings,
                )
                .1
            } else {
                target.local_transform
            };
            let base_local = initial
                .find_control_index(source_name)
                .map_or_else(FTransform::identity, |i| {
                    initial.copy_of_controls[i].local_transform
                });
            let blended = FTransform {
                translation: math_lib::vec3_lerp(
                    base_local.translation,
                    target_local.translation,
                    t,
                ),
                rotation: math_lib::quat_slerp(base_local.rotation, target_local.rotation, t),
                scale: math_lib::vec3_lerp(base_local.scale, target_local.scale, t),
            };
            out.push((source_name.to_string(), blended));
        }
        out
    }
}

/// Asset wrapping a ControlRig pose and its mirror lookup table matching UE 6 UControlRigPoseAsset.
#[derive(Debug, Default, Clone)]
pub struct UControlRigPoseAsset {
    pub pose: FControlRigControlPose,
    pub mirror_match_table: FControlRigPoseMirrorTable,
}

impl UControlRigPoseAsset {
    /// Return all control names stored in the asset pose.
    pub fn control_names(&self) -> Vec<String> {
        self.pose.control_names()
    }

    /// Rename a stored control inside the pose asset.
    pub fn replace_control_name(&mut self, current_name: &str, new_name: &str) -> bool {
        self.pose.replace_control_name(current_name, new_name)
    }

    /// Return whether `control_name` has a left/right mirror match in the cached table.
    pub fn does_mirror_match(&self, control_name: &str) -> bool {
        self.mirror_match_table.is_matched(control_name)
    }
}
