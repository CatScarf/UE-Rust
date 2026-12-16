use crate::control_rig_asset_reference::FControlRigAssetStrongReference;
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_defines::ERigElementType;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use ue_core::transform::FTransform;

/// Display actor mirroring a ControlRig's controls in a level matching UE 6 AControlRigControlActor.
#[derive(Debug, Clone)]
pub struct AControlRigControlActor {
    pub control_rig_asset_reference: FControlRigAssetStrongReference,
    pub refresh_on_tick: bool,
    pub is_selectable: bool,
    pub color_parameter: String,
    pub cast_shadows: bool,
    pub control_names: Vec<String>,
    pub shape_transforms: Vec<FTransform>,
}

impl Default for AControlRigControlActor {
    /// Construct a default display actor with tick refresh enabled.
    fn default() -> Self {
        Self {
            control_rig_asset_reference: FControlRigAssetStrongReference::default(),
            refresh_on_tick: true,
            is_selectable: true,
            color_parameter: "Color".to_string(),
            cast_shadows: false,
            control_names: Vec::new(),
            shape_transforms: Vec::new(),
        }
    }
}

impl AControlRigControlActor {
    /// Clear all cached display control names and shape transforms.
    pub fn clear(&mut self) {
        self.control_names.clear();
        self.shape_transforms.clear();
    }

    /// Rebuild tracked control names and world transforms from a live hierarchy.
    pub fn refresh_from_hierarchy(&mut self, hierarchy: &mut URigHierarchy) {
        self.clear();
        let keys = hierarchy.keys_by_type(ERigElementType::Control as u8);
        for key in keys {
            if let Some(idx) = hierarchy.index_of(&key) {
                let global = hierarchy.get_transform(idx, ERigTransformType::CurrentGlobal);
                self.control_names.push(key.name);
                self.shape_transforms.push(global);
            }
        }
    }

    /// Reset tracked state and refresh from `hierarchy`.
    pub fn reset_control_actor(&mut self, hierarchy: &mut URigHierarchy) {
        self.refresh_from_hierarchy(hierarchy);
    }
}
