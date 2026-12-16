use crate::anim_node_control_rig_base::FAnimNodeControlRigBase;
use crate::control_rig_asset_reference::FControlRigAssetStrongReference;

/// Animation graph node driven by an externally owned ControlRig instance matching UE 6 FAnimNode_ControlRig_ExternalSource.
#[derive(Debug, Default, Clone)]
pub struct FAnimNodeControlRigExternalSource {
    pub base: FAnimNodeControlRigBase,
    pub external_rig_name: Option<String>,
}

impl FAnimNodeControlRigExternalSource {
    /// Bind an externally managed ControlRig instance identifier and optional asset reference.
    pub fn set_control_rig(
        &mut self,
        rig_name: Option<String>,
        asset_ref: FControlRigAssetStrongReference,
    ) {
        self.external_rig_name = rig_name;
        self.base.asset_reference = asset_ref;
    }

    /// Return the currently bound external ControlRig identifier.
    pub fn control_rig_name(&self) -> Option<&str> {
        self.external_rig_name.as_deref()
    }

    /// Return the active ControlRig asset reference.
    pub fn control_rig_asset_reference(&self) -> &FControlRigAssetStrongReference {
        &self.base.asset_reference
    }

    /// Initialize base node mappings for the bound external source.
    pub fn initialize_any_thread(&mut self, enable_pose_adapter: bool) {
        self.base.initialize_any_thread(enable_pose_adapter);
    }
}
