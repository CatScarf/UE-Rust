use crate::rig_hierarchy_defines::EElementNameDisplayMode;
use rig_vm::rig_vm_math_library::FRigVMMirrorSettings;
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use std::collections::BTreeMap;

/// Per-pin expansion map matching UE 6 FControlRigSettingsPerPinBool.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigSettingsPerPinBool {
    pub values: BTreeMap<String, bool>,
}

/// Multi-rig tree display filter mode matching UE 6 EMultiRigTreeDisplayMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMultiRigTreeDisplayMode {
    #[default]
    All,
    SelectedRigs,
    SelectedModules,
}

/// Bitmask flags controlling modular rig connector visibility in the hierarchy editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EModularRigHierarchyEditorConnectorVisibilityFlags(pub u8);

impl EModularRigHierarchyEditorConnectorVisibilityFlags {
    pub const SHOW_PRIMARY_CONNECTORS: Self = Self(1);
    pub const SHOW_SECONDARY_CONNECTORS: Self = Self(1 << 1);
    pub const SHOW_OPTIONAL_CONNECTORS: Self = Self(1 << 2);
    pub const SHOW_UNRESOLVED_CONNECTORS: Self = Self(1 << 3);
    pub const DEFAULT: Self =
        Self(Self::SHOW_PRIMARY_CONNECTORS.0 | Self::SHOW_UNRESOLVED_CONNECTORS.0);

    /// Return true when any bit from `other` is set on this mask.
    pub const fn has_any(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

impl Default for EModularRigHierarchyEditorConnectorVisibilityFlags {
    /// Default to showing primary and unresolved connectors.
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Global ControlRig project settings matching UE 6 UControlRigSettings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UControlRigSettings {
    pub default_shape_library: String,
    pub default_root_module: String,
}

impl Default for UControlRigSettings {
    /// Initialize default ControlRig asset paths matching UE 6 UControlRigSettings constructor.
    fn default() -> Self {
        Self {
            default_shape_library:
                "/ControlRig/Controls/DefaultGizmoLibraryNormalized.DefaultGizmoLibraryNormalized"
                    .to_string(),
            default_root_module: "/ControlRig/Modules/Modules56/Root.Root".to_string(),
        }
    }
}

/// Per-user ControlRig editor settings matching UE 6 UControlRigEditorSettings.
#[derive(Debug, Clone, PartialEq)]
pub struct UControlRigEditorSettings {
    pub reset_controls_on_compile: bool,
    pub reset_controls_on_pin_value_interaction: bool,
    pub reset_pose_when_toggling_event_queue: bool,
    pub enable_undo_for_pose_interaction: bool,
    pub reset_control_transforms_on_compile: bool,
    pub rig_unit_pin_expansion: BTreeMap<String, FControlRigSettingsPerPinBool>,
    pub enable_flashlight_in_dependency_viewer: bool,
    pub construction_event_border_color: FRigVMLinearColor,
    pub backwards_solve_border_color: FRigVMLinearColor,
    pub backwards_and_forwards_border_color: FRigVMLinearColor,
    pub show_schematic_view_in_modular_rig: bool,
    pub schematic_viewport_show_empty_sockets_only: bool,
    pub show_stacked_hierarchy: bool,
    pub max_stack_size: i32,
    pub left_mouse_drag_does_marquee: bool,
    pub arrange_by_modules: bool,
    pub flatten_modules: bool,
    pub outliner_multi_rig_display_mode: EMultiRigTreeDisplayMode,
    pub element_name_display_mode: EElementNameDisplayMode,
    pub focus_on_selection: bool,
    pub display_nulls: bool,
    pub display_sockets: bool,
    pub hide_control_shapes: bool,
    pub show_controls_as_overlay: bool,
    pub display_axes_on_selection: bool,
    pub axis_scale: f32,
    pub axis_thickness: f32,
    pub filter_asset_by_skeleton: bool,
    pub mirror_settings: FRigVMMirrorSettings,
    pub modular_rig_hierarchy_hidden_columns: Vec<String>,
    pub compile_resets_event_queue: bool,
    modular_rig_hierarchy_connector_visibility_flags: u8,
}

impl Default for UControlRigEditorSettings {
    /// Initialize editor settings matching UE 6 UControlRigEditorSettings defaults.
    fn default() -> Self {
        Self {
            reset_controls_on_compile: true,
            reset_controls_on_pin_value_interaction: false,
            reset_pose_when_toggling_event_queue: true,
            enable_undo_for_pose_interaction: true,
            reset_control_transforms_on_compile: true,
            rig_unit_pin_expansion: BTreeMap::new(),
            enable_flashlight_in_dependency_viewer: true,
            construction_event_border_color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            backwards_solve_border_color: FRigVMLinearColor::new(1.0, 1.0, 0.0, 1.0),
            backwards_and_forwards_border_color: FRigVMLinearColor::new(0.0, 0.0, 1.0, 1.0),
            show_schematic_view_in_modular_rig: true,
            schematic_viewport_show_empty_sockets_only: true,
            show_stacked_hierarchy: false,
            max_stack_size: 16,
            left_mouse_drag_does_marquee: true,
            arrange_by_modules: true,
            flatten_modules: false,
            outliner_multi_rig_display_mode: EMultiRigTreeDisplayMode::All,
            element_name_display_mode: EElementNameDisplayMode::AssetDefault,
            focus_on_selection: true,
            display_nulls: false,
            display_sockets: false,
            hide_control_shapes: false,
            show_controls_as_overlay: false,
            display_axes_on_selection: true,
            axis_scale: 10.0,
            axis_thickness: 0.0,
            filter_asset_by_skeleton: true,
            mirror_settings: FRigVMMirrorSettings::default(),
            modular_rig_hierarchy_hidden_columns: vec![
                "ModuleClass".to_string(),
                "ModuleTags".to_string(),
            ],
            compile_resets_event_queue: true,
            modular_rig_hierarchy_connector_visibility_flags:
                EModularRigHierarchyEditorConnectorVisibilityFlags::DEFAULT.0,
        }
    }
}

impl UControlRigEditorSettings {
    /// Return the modular rig hierarchy connector visibility flags.
    pub fn modular_rig_hierarchy_connector_visibility_flags(
        &self,
    ) -> EModularRigHierarchyEditorConnectorVisibilityFlags {
        EModularRigHierarchyEditorConnectorVisibilityFlags(
            self.modular_rig_hierarchy_connector_visibility_flags,
        )
    }

    /// Return true if any of the requested connector visibility flags are set.
    pub fn has_any_modular_rig_hierarchy_connector_visibility_flags(
        &self,
        flags: EModularRigHierarchyEditorConnectorVisibilityFlags,
    ) -> bool {
        self.modular_rig_hierarchy_connector_visibility_flags()
            .has_any(flags)
    }

    /// Update the modular rig hierarchy connector visibility flags.
    pub fn set_modular_rig_hierarchy_connector_visibility_flags(
        &mut self,
        flags: EModularRigHierarchyEditorConnectorVisibilityFlags,
    ) {
        self.modular_rig_hierarchy_connector_visibility_flags = flags.0;
    }

    /// Update skeleton asset filtering flag and return whether the value changed.
    pub fn set_filter_asset_by_skeleton(&mut self, filter: bool) -> bool {
        if self.filter_asset_by_skeleton != filter {
            self.filter_asset_by_skeleton = filter;
            return true;
        }
        false
    }
}
