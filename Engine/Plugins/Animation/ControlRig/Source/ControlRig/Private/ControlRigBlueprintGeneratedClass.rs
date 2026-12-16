use crate::control_rig_asset_reference::FControlRigAssetStrongReference;
use crate::control_rig_runtime_asset::FRigHierarchySettings;
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_cache::FRigElementKeyRedirector;
use crate::rig_hierarchy_defines::{FRigElementKey, FRigElementKeyCollection};
use crate::rig_influence_map::FRigInfluenceMapPerEvent;
use crate::rig_module_defines::{
    EControlRigType, FModularRigSettings, FModuleReferenceData, FRigModuleSettings,
};
use std::collections::BTreeMap;

/// Compiled Blueprint generated class metadata for a ControlRig matching UE 6 UControlRigBlueprintGeneratedClass.
#[derive(Debug, Clone)]
pub struct UControlRigBlueprintGeneratedClass {
    pub class_path: String,
    pub preview_skeletal_mesh: String,
    pub exposes_animatable_controls: bool,
    pub allow_multiple_instances: bool,
    pub control_rig_type: EControlRigType,
    pub item_type_display_name: String,
    pub rig_module_settings: FRigModuleSettings,
    pub module_reference_data: Vec<FModuleReferenceData>,
    pub custom_thumbnail: String,
    pub supports_inversion: bool,
    pub supports_controls: bool,
    pub default_hierarchy: URigHierarchy,
    pub hierarchy_settings: FRigHierarchySettings,
    pub modular_rig_settings: FModularRigSettings,
    pub influences: FRigInfluenceMapPerEvent,
    pub element_key_redirector: FRigElementKeyRedirector,
    pub array_connection_map: BTreeMap<FRigElementKey, FRigElementKeyCollection>,
    pub shape_libraries: Vec<String>,
}

impl Default for UControlRigBlueprintGeneratedClass {
    /// Construct default generated class metadata matching UE 6 defaults.
    fn default() -> Self {
        Self {
            class_path: String::new(),
            preview_skeletal_mesh: String::new(),
            exposes_animatable_controls: true,
            allow_multiple_instances: false,
            control_rig_type: EControlRigType::IndependentRig,
            item_type_display_name: "Control Rig".to_string(),
            rig_module_settings: FRigModuleSettings::default(),
            module_reference_data: Vec::new(),
            custom_thumbnail: String::new(),
            supports_inversion: false,
            supports_controls: true,
            default_hierarchy: URigHierarchy::default(),
            hierarchy_settings: FRigHierarchySettings::default(),
            modular_rig_settings: FModularRigSettings::default(),
            influences: FRigInfluenceMapPerEvent::default(),
            element_key_redirector: FRigElementKeyRedirector::default(),
            array_connection_map: BTreeMap::new(),
            shape_libraries: Vec::new(),
        }
    }
}

impl UControlRigBlueprintGeneratedClass {
    /// Return true when this generated class represents a ControlRig module.
    pub fn is_control_rig_module(&self) -> bool {
        self.control_rig_type == EControlRigType::RigModule
    }

    /// Return a strong reference targeting this Blueprint generated class.
    pub fn asset_reference(&self) -> FControlRigAssetStrongReference {
        FControlRigAssetStrongReference::from_blueprint_class(self.class_path.clone())
    }
}
