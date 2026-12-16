use crate::rig_hierarchy_defines::FRigElementKey;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use rig_vm::rig_vm_math_library as math_lib;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

/// Dependent transform tracking entry matching UE 6 FControlRigPoseAdapter::FDependentTransform.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigDependentTransform {
    pub key: FRigElementKey,
    pub element_index: i32,
    pub current_local_dirty_idx: i32,
    pub current_global_dirty_idx: i32,
}

/// High-throughput skeleton-to-ControlRig pose adapter matching UE 6 FControlRigPoseAdapter.
#[derive(Debug, Clone)]
pub struct FControlRigPoseAdapter {
    pub parent_pose_indices: Vec<Option<usize>>,
    pub requires_hierarchy_for_space_conversion: Vec<bool>,
    pub local_pose_indices: Vec<i32>,
    pub global_pose_indices: Vec<i32>,
    pub mapped_pose_bone_indices: Vec<u16>,
    pub sorted_local_storage_indices: Vec<i32>,
    pub sorted_global_storage_indices: Vec<i32>,
    pub pose_curve_to_hierarchy_curve: Vec<i32>,
    pub hierarchy_curve_lookup: BTreeMap<String, i32>,
    pub bones_to_reset_to_initial: Vec<i32>,
    pub element_index_to_pose_index: BTreeMap<u16, u16>,
    pub pose_index_to_element_index: Vec<i32>,
    pub dependents: Vec<FControlRigDependentTransform>,
    pub transfer_in_local_space: bool,
    pub requires_reset_pose_to_initial: bool,
    pub enabled: bool,
    pub local_transforms: Vec<FTransform>,
    pub global_transforms: Vec<FTransform>,
    pub local_dirty: Vec<bool>,
    pub global_dirty: Vec<bool>,
}

impl Default for FControlRigPoseAdapter {
    /// Construct an enabled local-space pose adapter.
    fn default() -> Self {
        Self {
            parent_pose_indices: Vec::new(),
            requires_hierarchy_for_space_conversion: Vec::new(),
            local_pose_indices: Vec::new(),
            global_pose_indices: Vec::new(),
            mapped_pose_bone_indices: Vec::new(),
            sorted_local_storage_indices: Vec::new(),
            sorted_global_storage_indices: Vec::new(),
            pose_curve_to_hierarchy_curve: Vec::new(),
            hierarchy_curve_lookup: BTreeMap::new(),
            bones_to_reset_to_initial: Vec::new(),
            element_index_to_pose_index: BTreeMap::new(),
            pose_index_to_element_index: Vec::new(),
            dependents: Vec::new(),
            transfer_in_local_space: true,
            requires_reset_pose_to_initial: true,
            enabled: true,
            local_transforms: Vec::new(),
            global_transforms: Vec::new(),
            local_dirty: Vec::new(),
            global_dirty: Vec::new(),
        }
    }
}

impl FControlRigPoseAdapter {
    /// Return the number of mapped bones managed by this pose adapter.
    pub fn num_bones(&self) -> usize {
        self.local_pose_indices.len()
    }

    /// Initialize bone topology and allocate synchronized local/global transform buffers.
    pub fn configure_bones(&mut self, parent_indices: Vec<Option<usize>>) {
        let count = parent_indices.len();
        self.parent_pose_indices = parent_indices;
        self.requires_hierarchy_for_space_conversion = vec![false; count];
        self.local_pose_indices = (0..count as i32).collect();
        self.global_pose_indices = (0..count as i32).collect();
        self.mapped_pose_bone_indices = (0..count as u16).collect();
        self.sorted_local_storage_indices = (0..count as i32).collect();
        self.sorted_global_storage_indices = (0..count as i32).collect();
        self.local_transforms = vec![FTransform::identity(); count];
        self.global_transforms = vec![FTransform::identity(); count];
        self.local_dirty = vec![false; count];
        self.global_dirty = vec![true; count];
    }

    /// Copy local-space bone transforms into the adapter and mark global transforms dirty.
    pub fn copy_local_bones_from(&mut self, pose_bones: &[FTransform]) {
        let count = pose_bones.len().min(self.local_transforms.len());
        self.local_transforms[..count].copy_from_slice(&pose_bones[..count]);
        self.local_dirty[..count].fill(false);
        self.global_dirty[..count].fill(true);
    }

    /// Copy local-space bone transforms out of the adapter into a target pose slice.
    pub fn copy_local_bones_to(&self, out_pose: &mut [FTransform]) {
        let count = out_pose.len().min(self.local_transforms.len());
        out_pose[..count].copy_from_slice(&self.local_transforms[..count]);
    }

    /// Update dirty flags so either local or global transforms act as primary source.
    pub fn update_dirty_states(&mut self, local_is_primary: Option<bool>) {
        let primary_local = local_is_primary.unwrap_or(self.transfer_in_local_space);
        self.local_dirty.fill(!primary_local);
        self.global_dirty.fill(primary_local);
    }

    /// Compute all dirty global transforms from local transforms in topological parent order.
    pub fn convert_to_global_pose(&mut self) {
        let count = self.local_transforms.len();
        for idx in 0..count {
            if !self.global_dirty[idx] {
                continue;
            }
            let local = self.local_transforms[idx];
            let global = if let Some(parent_idx) = self.parent_pose_indices[idx]
                && parent_idx < count
            {
                FRigVMFunctionMathTransformOps::mul(&local, &self.global_transforms[parent_idx])
            } else {
                local
            };
            self.global_transforms[idx] = global;
            self.global_dirty[idx] = false;
        }
    }

    /// Compute all dirty local transforms from global transforms using parent globals.
    pub fn convert_to_local_pose(&mut self) {
        let count = self.global_transforms.len();
        for idx in 0..count {
            if !self.local_dirty[idx] {
                continue;
            }
            let global = self.global_transforms[idx];
            let local = if let Some(parent_idx) = self.parent_pose_indices[idx]
                && parent_idx < count
            {
                math_lib::transform_get_relative(&global, &self.global_transforms[parent_idx])
            } else {
                global
            };
            self.local_transforms[idx] = local;
            self.local_dirty[idx] = false;
        }
    }

    /// Build the case-insensitive curve name to hierarchy index lookup table.
    pub fn set_hierarchy_curves_lookup(&mut self, curve_names: &[String]) {
        self.hierarchy_curve_lookup.clear();
        for (idx, name) in curve_names.iter().enumerate() {
            self.hierarchy_curve_lookup
                .insert(name.to_ascii_lowercase(), idx as i32);
        }
    }
}
