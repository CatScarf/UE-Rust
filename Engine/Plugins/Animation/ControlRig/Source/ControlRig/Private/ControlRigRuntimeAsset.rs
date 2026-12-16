use crate::control_rig_asset_reference::FControlRigAssetStrongReference;
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_cache::FRigElementKeyRedirector;
use crate::rig_hierarchy_defines::{FRigElementKey, FRigElementKeyCollection};
use crate::rig_influence_map::FRigInfluenceMapPerEvent;
use crate::rig_module_defines::{
    EControlRigType, FModularRigSettings, FModuleReferenceData, FRigModuleSettings,
};
use std::collections::BTreeMap;

/// Hierarchy display and validation settings matching UE 6 FRigHierarchySettings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FRigHierarchySettings {
    pub procedural_element_limit: i32,
}

impl Default for FRigHierarchySettings {
    /// Initialize UE 6's default procedural element cap (2000).
    fn default() -> Self {
        Self {
            procedural_element_limit: 2000,
        }
    }
}

/// Blueprint-independent ControlRig runtime asset matching UE 6 UControlRigRuntimeAsset.
#[derive(Debug, Clone)]
pub struct UControlRigRuntimeAsset {
    pub asset_path: String,
    pub hierarchy: URigHierarchy,
    pub hierarchy_settings: FRigHierarchySettings,
    pub modular_rig_settings: FModularRigSettings,
    pub rig_module_settings: FRigModuleSettings,
    pub control_rig_type: EControlRigType,
    pub item_type_display_name: String,
    pub source_hierarchy_import: String,
    pub source_curve_import: String,
    pub preview_skeletal_mesh: String,
    pub module_reference_data: Vec<FModuleReferenceData>,
    pub array_connection_map: BTreeMap<FRigElementKey, FRigElementKeyCollection>,
    pub influences: FRigInfluenceMapPerEvent,
    pub supports_inversion: bool,
    pub supports_controls: bool,
    pub exposes_animatable_controls: bool,
    pub allow_multiple_instances: bool,
    pub custom_thumbnail: String,
    pub shape_libraries: Vec<String>,
    pub element_key_redirector: FRigElementKeyRedirector,
    pub supported_events: Vec<String>,
}

impl Default for UControlRigRuntimeAsset {
    /// Construct a default independent ControlRig runtime asset.
    fn default() -> Self {
        Self {
            asset_path: String::new(),
            hierarchy: URigHierarchy::default(),
            hierarchy_settings: FRigHierarchySettings::default(),
            modular_rig_settings: FModularRigSettings::default(),
            rig_module_settings: FRigModuleSettings::default(),
            control_rig_type: EControlRigType::IndependentRig,
            item_type_display_name: "Control Rig".to_string(),
            source_hierarchy_import: String::new(),
            source_curve_import: String::new(),
            preview_skeletal_mesh: String::new(),
            module_reference_data: Vec::new(),
            array_connection_map: BTreeMap::new(),
            influences: FRigInfluenceMapPerEvent::default(),
            supports_inversion: false,
            supports_controls: true,
            exposes_animatable_controls: true,
            allow_multiple_instances: false,
            custom_thumbnail: String::new(),
            shape_libraries: Vec::new(),
            element_key_redirector: FRigElementKeyRedirector::default(),
            supported_events: Vec::new(),
        }
    }
}

impl UControlRigRuntimeAsset {
    /// Return a strong reference pointing to this runtime asset.
    pub fn asset_reference(&self) -> FControlRigAssetStrongReference {
        FControlRigAssetStrongReference::from_runtime_asset(self.asset_path.clone())
    }

    /// Return true when this asset is authored as a reusable Rig Module.
    pub fn is_rig_module(&self) -> bool {
        self.control_rig_type == EControlRigType::RigModule
    }

    /// Return true when this asset is authored as a Modular Rig.
    pub fn is_modular_rig(&self) -> bool {
        self.control_rig_type == EControlRigType::ModularRig
    }

    /// Refresh supported event flags (such as `supports_inversion`) from `supported_events`.
    pub fn update_supported_event_names(&mut self, events: Vec<String>) {
        self.supports_inversion = events
            .iter()
            .any(|e| e.eq_ignore_ascii_case("BackwardsSolve"));
        self.supported_events = events;
    }
}
