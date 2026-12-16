use crate::control_rig_asset_user_data::UControlRigShapeLibraryLink;
use crate::control_rig_gizmo_library::UControlRigShapeLibrary;
use crate::modular_rig_rule_manager::FModularRigResolveResult;
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_defines::{EElementNameDisplayMode, FRigElementKey};
use crate::rig_promise_store::FRigPromiseStore;
use rig_vm::rig_vm_draw_interface::FRigVMDrawInterface;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

/// Bitmask describing active viewport/control interaction matching UE 6 EControlRigInteractionType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigInteractionType {
    #[default]
    None = 0,
    Translate = 1 << 0,
    Rotate = 1 << 1,
    Scale = 1 << 2,
    Value = 1 << 3,
    All = (1 << 0) | (1 << 1) | (1 << 2),
}

/// Metadata namespace scope selector matching UE 6 ERigMetaDataNameSpace.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigMetaDataNameSpace {
    #[default]
    None = 0,
    SelfScope = 1,
    Parent = 2,
    Root = 3,
    Last = 4,
}

/// Per-asset hierarchy display and procedural element cap settings matching UE 6 FRigHierarchySettings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigHierarchySettings {
    pub element_name_display_mode: EElementNameDisplayMode,
    pub procedural_element_limit: i32,
    pub promise_store: FRigPromiseStore,
}

impl Default for FRigHierarchySettings {
    /// Initialize with Auto name display and UE 6's default limit of 2,000 procedural elements.
    fn default() -> Self {
        Self {
            element_name_display_mode: EElementNameDisplayMode::Auto,
            procedural_element_limit: 2000,
            promise_store: FRigPromiseStore::default(),
        }
    }
}

/// Shared execution data available to ControlRig units matching UE 6 FRigUnitContext.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitContext {
    pub hierarchy_settings: FRigHierarchySettings,
    pub interaction_type: u8,
    pub elements_being_interacted: Vec<FRigElementKey>,
    pub connection_resolve: FModularRigResolveResult,
    pub anim_attributes: BTreeMap<(String, i32), String>,
    pub user_data: Vec<UControlRigShapeLibraryLink>,
    pub shape_libraries: Vec<UControlRigShapeLibrary>,
}

impl FRigUnitContext {
    /// Return true when any interaction bit in `EControlRigInteractionType` is active.
    pub fn is_interacting(&self) -> bool {
        self.interaction_type != EControlRigInteractionType::None as u8
    }

    /// Look up namespaced user data value by `namespace` and `path`.
    pub fn find_user_data(&self, namespace: &str, path: &str) -> Option<String> {
        for ud in &self.user_data {
            if ud.namespace.eq_ignore_ascii_case(namespace)
                && let Ok(vals) = ud.query_user_data(path)
                && let Some(first) = vals.first()
            {
                return Some(first.clone());
            }
        }
        None
    }

    /// Return true when any attached shape library defines `shape_name`.
    pub fn shape_exists(&self, shape_name: &str) -> bool {
        self.shape_libraries
            .iter()
            .any(|lib| lib.shape_by_name(shape_name, false).is_some())
    }
}

/// Execution context passed into every mutable ControlRig unit matching UE 6 FControlRigExecuteContext.
#[derive(Debug, Clone)]
pub struct FControlRigExecuteContext {
    pub hierarchy: URigHierarchy,
    pub unit_context: FRigUnitContext,
    pub draw_interface: FRigVMDrawInterface,
    pub delta_time: f32,
    pub absolute_time: f32,
    pub event_name: String,
    pub to_world_space_transform: FTransform,
    pub module_name_prefix: String,
}

impl Default for FControlRigExecuteContext {
    /// Initialize with an empty hierarchy, identity world transform, and `1/60`s delta time.
    fn default() -> Self {
        Self {
            hierarchy: URigHierarchy::default(),
            unit_context: FRigUnitContext::default(),
            draw_interface: FRigVMDrawInterface::default(),
            delta_time: 1.0 / 60.0,
            absolute_time: 0.0,
            event_name: "ForwardsSolve".to_string(),
            to_world_space_transform: FTransform::identity(),
            module_name_prefix: String::new(),
        }
    }
}

impl FControlRigExecuteContext {
    /// Convert a local element name into a namespaced name when executing inside a module.
    pub fn adapt_metadata_name(&self, name: &str, namespace: ERigMetaDataNameSpace) -> String {
        match namespace {
            ERigMetaDataNameSpace::None | ERigMetaDataNameSpace::Last => name.to_string(),
            ERigMetaDataNameSpace::SelfScope
            | ERigMetaDataNameSpace::Parent
            | ERigMetaDataNameSpace::Root => {
                if self.module_name_prefix.is_empty() {
                    name.to_string()
                } else {
                    format!("{}{name}", self.module_name_prefix)
                }
            }
        }
    }
}
