use crate::rig_vm_variant::FRigVMTag;

/// Post-compile save policy matching UE 6 ERigVMSaveOnCompile.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMSaveOnCompile {
    #[default]
    Never,
    SuccessOnly,
    Always,
}

/// RigVM editor configuration matching UE 6 URigVMEditorSettings.
#[derive(Debug, Clone, PartialEq)]
pub struct URigVMEditorSettings {
    pub save_on_compile: ERigVMSaveOnCompile,
    pub highlight_similar_nodes: bool,
    pub fade_out_unrelated_nodes: bool,
    pub use_flash_light: bool,
    pub auto_link_mutable_nodes: bool,
    pub direct_reroute_node_editing: bool,
    pub enable_context_menu_time_slicing: bool,
    pub enable_fuzzy_search_in_action_menu: bool,
    pub minimum_fuzzy_score: f32,
}

impl Default for URigVMEditorSettings {
    /// Construct editor settings matching UE 6 URigVMEditorSettings constructor defaults.
    fn default() -> Self {
        Self {
            save_on_compile: ERigVMSaveOnCompile::Never,
            highlight_similar_nodes: false,
            fade_out_unrelated_nodes: false,
            use_flash_light: false,
            auto_link_mutable_nodes: false,
            direct_reroute_node_editing: false,
            enable_context_menu_time_slicing: true,
            enable_fuzzy_search_in_action_menu: false,
            minimum_fuzzy_score: 25.0,
        }
    }
}

impl URigVMEditorSettings {
    /// Return the UE 6 developer settings category name.
    pub const fn category_name(&self) -> &'static str {
        "ContentEditors"
    }
}

/// RigVM project settings matching UE 6 URigVMProjectSettings.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct URigVMProjectSettings {
    pub variant_tags: Vec<FRigVMTag>,
}

impl URigVMProjectSettings {
    /// Find a variant tag by exact name.
    pub fn find_tag(&self, tag_name: &str) -> Option<&FRigVMTag> {
        self.variant_tags.iter().find(|tag| tag.name == tag_name)
    }

    /// Return a copy of the matching variant tag, or a default invalid tag when absent.
    pub fn get_tag(&self, tag_name: &str) -> FRigVMTag {
        self.find_tag(tag_name).cloned().unwrap_or_default()
    }
}
