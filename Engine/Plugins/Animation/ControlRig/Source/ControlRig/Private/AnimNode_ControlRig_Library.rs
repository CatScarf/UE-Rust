use crate::anim_node_control_rig_base::FAnimNodeControlRigBase;
use crate::control_rig_asset_reference::FControlRigAssetStrongReference;

/// Result of converting a generic anim node reference matching UE 6 EAnimNodeReferenceConversionResult.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EAnimNodeReferenceConversionResult {
    Succeeded = 0,
    #[default]
    Failed = 1,
}

/// Typed handle referencing a ControlRig anim graph node matching UE 6 FControlRigReference.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigReference {
    pub node_index: Option<usize>,
    pub asset_reference: FControlRigAssetStrongReference,
}

/// Blueprint function library for operating on FAnimNode_ControlRig nodes matching UE 6 UAnimNodeControlRigLibrary.
pub struct UAnimNodeControlRigLibrary;

impl UAnimNodeControlRigLibrary {
    /// Convert an optional anim node index into a typed FControlRigReference.
    pub fn convert_to_control_rig(
        node_index: Option<usize>,
    ) -> (FControlRigReference, EAnimNodeReferenceConversionResult) {
        match node_index {
            Some(idx) => (
                FControlRigReference {
                    node_index: Some(idx),
                    asset_reference: FControlRigAssetStrongReference::default(),
                },
                EAnimNodeReferenceConversionResult::Succeeded,
            ),
            None => (
                FControlRigReference::default(),
                EAnimNodeReferenceConversionResult::Failed,
            ),
        }
    }

    /// Assign a legacy Blueprint ControlRig class path onto `node` and `reference`.
    pub fn set_control_rig_class(
        reference: &mut FControlRigReference,
        node: &mut FAnimNodeControlRigBase,
        class_path: impl Into<String>,
    ) {
        let asset_ref = FControlRigAssetStrongReference::from_blueprint_class(class_path);
        Self::set_control_rig_asset_reference(reference, node, asset_ref);
    }

    /// Assign a strong ControlRig asset reference onto `node` and `reference`.
    pub fn set_control_rig_asset_reference(
        reference: &mut FControlRigReference,
        node: &mut FAnimNodeControlRigBase,
        asset_reference: FControlRigAssetStrongReference,
    ) {
        reference.asset_reference = asset_reference.clone();
        node.asset_reference = asset_reference;
    }
}
