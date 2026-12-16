use crate::control_rig_asset_reference::FControlRigAssetStrongReference;
use crate::control_rig_hierarchy_mappings::{FControlRigHierarchyMappings, FControlRigIOSettings};
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

/// Named event entry in an AnimNode ControlRig execution queue matching UE 6 FControlRigAnimNodeEventName.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigAnimNodeEventName {
    pub event_name: String,
}

/// Base animation graph node for evaluating ControlRig poses matching UE 6 FAnimNode_ControlRigBase.
#[derive(Debug, Clone)]
pub struct FAnimNodeControlRigBase {
    pub reset_input_pose_to_initial: bool,
    pub transfer_input_pose: bool,
    pub transfer_input_curves: bool,
    pub transfer_pose_in_global_space: bool,
    pub input_bones_to_transfer: Vec<String>,
    pub output_bones_to_transfer: Vec<String>,
    pub input_settings: FControlRigIOSettings,
    pub output_settings: FControlRigIOSettings,
    pub execute: bool,
    pub internal_blend_alpha: f32,
    pub event_queue: Vec<FControlRigAnimNodeEventName>,
    pub clear_event_queue_required: bool,
    pub requires_initialization: bool,
    pub hierarchy_mappings: FControlRigHierarchyMappings,
    pub asset_reference: FControlRigAssetStrongReference,
}

impl Default for FAnimNodeControlRigBase {
    /// Initialize with UE 6's default pose/curve transfer flags and blend alpha `1.0`.
    fn default() -> Self {
        Self {
            reset_input_pose_to_initial: true,
            transfer_input_pose: true,
            transfer_input_curves: true,
            transfer_pose_in_global_space: false,
            input_bones_to_transfer: Vec::new(),
            output_bones_to_transfer: Vec::new(),
            input_settings: FControlRigIOSettings::default(),
            output_settings: FControlRigIOSettings::default(),
            execute: true,
            internal_blend_alpha: 1.0,
            event_queue: Vec::new(),
            clear_event_queue_required: false,
            requires_initialization: true,
            hierarchy_mappings: FControlRigHierarchyMappings::default(),
            asset_reference: FControlRigAssetStrongReference::default(),
        }
    }
}

impl FAnimNodeControlRigBase {
    /// Return true when execution is enabled, blend alpha is positive, and mappings are ready.
    pub fn can_execute(&self) -> bool {
        self.execute && self.internal_blend_alpha > 0.0 && self.hierarchy_mappings.can_execute()
    }

    /// Initialize hierarchy mappings and mark the node ready for pose evaluation.
    pub fn initialize_any_thread(&mut self, enable_pose_adapter: bool) {
        self.hierarchy_mappings
            .initialize_instance(enable_pose_adapter);
        self.requires_initialization = false;
    }

    /// Transfer input bone transforms and curves into `hierarchy`.
    pub fn update_input(
        &self,
        hierarchy: &mut URigHierarchy,
        skeleton_pose: &[FTransform],
        skeleton_curves: &BTreeMap<String, f32>,
    ) {
        if self.reset_input_pose_to_initial {
            hierarchy.reset_pose_to_initial(ERigElementType::TRANSFORM_TYPES_MASK);
        }
        if self.transfer_input_pose && self.input_settings.update_pose {
            let xf_type = if self.transfer_pose_in_global_space {
                ERigTransformType::CurrentGlobal
            } else {
                ERigTransformType::CurrentLocal
            };
            for &(skel_idx, rig_idx) in &self.hierarchy_mappings.bone_input_mapping_by_index {
                if let Some(&xf) = skeleton_pose.get(usize::from(skel_idx)) {
                    hierarchy.set_transform(usize::from(rig_idx), xf, xf_type, false);
                }
            }
        }
        if self.transfer_input_curves && self.input_settings.update_curves {
            for (curve_name, &value) in skeleton_curves {
                let key = FRigElementKey::new(curve_name.clone(), ERigElementType::Curve);
                if let Some(idx) = hierarchy.index_of(&key) {
                    hierarchy.set_curve_value(idx, value);
                }
            }
        }
    }

    /// Transfer evaluated bone transforms and curves out of `hierarchy` with `internal_blend_alpha` blending.
    pub fn update_output(
        &self,
        hierarchy: &mut URigHierarchy,
        out_pose: &mut [FTransform],
        out_curves: &mut BTreeMap<String, f32>,
    ) {
        let alpha = self.internal_blend_alpha.clamp(0.0, 1.0);
        if self.output_settings.update_pose && alpha > 0.0 {
            let xf_type = if self.transfer_pose_in_global_space {
                ERigTransformType::CurrentGlobal
            } else {
                ERigTransformType::CurrentLocal
            };
            for &(skel_idx, rig_idx) in &self.hierarchy_mappings.bone_output_mapping_by_index {
                if let Some(slot) = out_pose.get_mut(usize::from(skel_idx)) {
                    let rig_xf = hierarchy.get_transform(usize::from(rig_idx), xf_type);
                    if (alpha - 1.0).abs() <= f32::EPSILON {
                        *slot = rig_xf;
                    } else {
                        *slot = blend_transform(*slot, rig_xf, f64::from(alpha));
                    }
                }
            }
        }
        if self.output_settings.update_curves {
            let curve_keys = hierarchy.keys_by_type(ERigElementType::Curve as u8);
            for key in curve_keys {
                if let Some(idx) = hierarchy.index_of(&key)
                    && let Some(val) = hierarchy.curve_value(idx)
                {
                    out_curves.insert(key.name, val);
                }
            }
        }
    }
}

/// Linearly blend translation/scale and nlerp rotation between two transforms.
fn blend_transform(a: FTransform, b: FTransform, alpha: f64) -> FTransform {
    let inv = 1.0 - alpha;
    let translation = [
        a.translation[0] * inv + b.translation[0] * alpha,
        a.translation[1] * inv + b.translation[1] * alpha,
        a.translation[2] * inv + b.translation[2] * alpha,
    ];
    let scale = [
        a.scale[0] * inv + b.scale[0] * alpha,
        a.scale[1] * inv + b.scale[1] * alpha,
        a.scale[2] * inv + b.scale[2] * alpha,
    ];
    let dot = a.rotation.0[0] * b.rotation.0[0]
        + a.rotation.0[1] * b.rotation.0[1]
        + a.rotation.0[2] * b.rotation.0[2]
        + a.rotation.0[3] * b.rotation.0[3];
    let sign = if dot < 0.0 { -1.0 } else { 1.0 };
    let mut r = [
        a.rotation.0[0] * inv + b.rotation.0[0] * sign * alpha,
        a.rotation.0[1] * inv + b.rotation.0[1] * sign * alpha,
        a.rotation.0[2] * inv + b.rotation.0[2] * sign * alpha,
        a.rotation.0[3] * inv + b.rotation.0[3] * sign * alpha,
    ];
    let len = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2] + r[3] * r[3]).sqrt();
    if len > 1.0e-8 {
        r[0] /= len;
        r[1] /= len;
        r[2] /= len;
        r[3] /= len;
    }
    FTransform {
        rotation: ue_core::transform::FQuat(r),
        translation,
        scale,
    }
}
