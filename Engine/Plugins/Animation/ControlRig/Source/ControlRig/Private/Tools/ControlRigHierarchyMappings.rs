use crate::control_rig_pose_adapter::FControlRigPoseAdapter;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

/// Input/output pose and curve transfer flags matching UE 6 FControlRigIOSettings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FControlRigIOSettings {
    pub update_pose: bool,
    pub update_curves: bool,
}

impl Default for FControlRigIOSettings {
    /// Enable both pose and curve transfer by default.
    fn default() -> Self {
        Self {
            update_pose: true,
            update_curves: true,
        }
    }
}

/// Skeleton-to-ControlRig bone and curve mapping state matching UE 6 FControlRigHierarchyMappings.
#[derive(Debug, Default, Clone)]
pub struct FControlRigHierarchyMappings {
    pub bone_input_mapping_by_index: Vec<(u16, u16)>,
    pub bone_output_mapping_by_index: Vec<(u16, u16)>,
    pub curve_mapping_by_index: Vec<(u16, String)>,
    pub bone_input_mapping_by_name: BTreeMap<String, u16>,
    pub bone_output_mapping_by_name: BTreeMap<String, u16>,
    pub curve_mapping_by_name: BTreeMap<String, String>,
    pub hierarchy_curve_copied: Vec<bool>,
    pub pose_adapter: Option<FControlRigPoseAdapter>,
    pub ref_pose_setter_hash: Option<i32>,
    pub enable_pose_adapter: bool,
}

impl FControlRigHierarchyMappings {
    /// Initialize mapping instance and allocate pose adapter when enabled.
    pub fn initialize_instance(&mut self, enable_pose_adapter: bool) {
        self.enable_pose_adapter = enable_pose_adapter;
        if enable_pose_adapter && self.pose_adapter.is_none() {
            self.pose_adapter = Some(FControlRigPoseAdapter::default());
        } else if !enable_pose_adapter {
            self.pose_adapter = None;
        }
    }

    /// Return true when execution is permitted (pose adapter disabled or allocated).
    pub fn can_execute(&self) -> bool {
        !self.enable_pose_adapter || self.pose_adapter.is_some()
    }

    /// Clear cached reference pose hash so ref pose will be re-applied next frame.
    pub fn reset_ref_pose_setter_hash(&mut self) {
        self.ref_pose_setter_hash = None;
    }

    /// Build input/output bone index pairs matching skeleton bone names to rig bone indices.
    pub fn build_bone_mappings(
        &mut self,
        skeleton_bones: &[String],
        rig_bones: &[String],
        input_filter: Option<&[String]>,
        output_filter: Option<&[String]>,
    ) {
        self.bone_input_mapping_by_index.clear();
        self.bone_output_mapping_by_index.clear();
        self.bone_input_mapping_by_name.clear();
        self.bone_output_mapping_by_name.clear();

        let rig_lookup: BTreeMap<String, u16> = rig_bones
            .iter()
            .enumerate()
            .map(|(i, n)| (n.to_ascii_lowercase(), i as u16))
            .collect();

        for (skel_idx, skel_name) in skeleton_bones.iter().enumerate() {
            let key = skel_name.to_ascii_lowercase();
            let Some(&rig_idx) = rig_lookup.get(&key) else {
                continue;
            };
            let skel_u16 = skel_idx as u16;
            let allow_in = input_filter.is_none_or(|f| {
                f.is_empty() || f.iter().any(|n| n.eq_ignore_ascii_case(skel_name))
            });
            if allow_in {
                self.bone_input_mapping_by_index.push((skel_u16, rig_idx));
                self.bone_input_mapping_by_name
                    .insert(key.clone(), skel_u16);
            }
            let allow_out = output_filter.is_none_or(|f| {
                f.is_empty() || f.iter().any(|n| n.eq_ignore_ascii_case(skel_name))
            });
            if allow_out {
                self.bone_output_mapping_by_index.push((skel_u16, rig_idx));
                self.bone_output_mapping_by_name.insert(key, skel_u16);
            }
        }
    }

    /// Transfer mapped bone transforms from a skeleton pose slice into a rig pose slice.
    pub fn transfer_input_pose(
        &self,
        skeleton_pose: &[FTransform],
        rig_pose: &mut [FTransform],
        settings: FControlRigIOSettings,
    ) {
        if !settings.update_pose {
            return;
        }
        for &(skel_idx, rig_idx) in &self.bone_input_mapping_by_index {
            if let (Some(&src), Some(dst)) = (
                skeleton_pose.get(usize::from(skel_idx)),
                rig_pose.get_mut(usize::from(rig_idx)),
            ) {
                *dst = src;
            }
        }
    }

    /// Transfer mapped bone transforms from a rig pose slice back into a skeleton pose slice.
    pub fn transfer_output_pose(
        &self,
        rig_pose: &[FTransform],
        skeleton_pose: &mut [FTransform],
        settings: FControlRigIOSettings,
    ) {
        if !settings.update_pose {
            return;
        }
        for &(skel_idx, rig_idx) in &self.bone_output_mapping_by_index {
            if let (Some(&src), Some(dst)) = (
                rig_pose.get(usize::from(rig_idx)),
                skeleton_pose.get_mut(usize::from(skel_idx)),
            ) {
                *dst = src;
            }
        }
    }

    /// Flip adapter dirty flags after FK evaluation so ConvertToLocalPose re-derives locals.
    pub fn update_dirty_states_after_evaluate(&mut self) {
        if let Some(adapter) = &mut self.pose_adapter {
            adapter.update_dirty_states(Some(false));
        }
    }
}
