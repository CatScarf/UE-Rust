use crate::data_layer_asset::EDataLayerType;

/// Runtime streaming state matching UE's EDataLayerRuntimeState.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum EDataLayerRuntimeState {
    #[default]
    Unloaded = 0,
    Loaded = 1,
    Activated = 2,
}

impl EDataLayerRuntimeState {
    /// Convert a Blueprint byte value into EDataLayerRuntimeState.
    pub fn from_byte(value: i32) -> Result<Self, String> {
        match value {
            0 => Ok(Self::Unloaded),
            1 => Ok(Self::Loaded),
            2 => Ok(Self::Activated),
            _ => Err(format!("Invalid EDataLayerRuntimeState {value}")),
        }
    }

    /// Parse a reflected EDataLayerRuntimeState enum name string.
    pub fn from_name(name: &str) -> Self {
        match name.rsplit("::").next().unwrap_or(name) {
            "Loaded" => Self::Loaded,
            "Activated" => Self::Activated,
            _ => Self::Unloaded,
        }
    }
}

/// Instanced DataLayer state tracked per world matching UDataLayerInstanceWithAsset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UDataLayerInstance {
    pub object_name: String,
    pub asset_path: Option<String>,
    pub data_layer_type: EDataLayerType,
    pub is_initially_visible: bool,
    pub is_initially_loaded_in_editor: bool,
    pub initial_runtime_state: EDataLayerRuntimeState,
    pub runtime_state: EDataLayerRuntimeState,
    pub effective_runtime_state: EDataLayerRuntimeState,
    pub parent_name: Option<String>,
}

impl Default for UDataLayerInstance {
    /// Initialize a DataLayer instance unloaded at runtime and visible in editor.
    fn default() -> Self {
        Self {
            object_name: String::new(),
            asset_path: None,
            data_layer_type: EDataLayerType::Editor,
            is_initially_visible: true,
            is_initially_loaded_in_editor: true,
            initial_runtime_state: EDataLayerRuntimeState::Unloaded,
            runtime_state: EDataLayerRuntimeState::Unloaded,
            effective_runtime_state: EDataLayerRuntimeState::Unloaded,
            parent_name: None,
        }
    }
}

impl UDataLayerInstance {
    /// Return true when this instance points to a runtime-modifiable DataLayer.
    pub fn is_runtime(&self) -> bool {
        self.data_layer_type == EDataLayerType::Runtime
    }

    /// Compare normalized package paths ignoring asset object suffixes.
    pub fn matches_asset(&self, path: &str) -> bool {
        self.asset_path
            .as_deref()
            .is_some_and(|mine| norm_path(mine).eq_ignore_ascii_case(norm_path(path)))
    }
}

/// Strip optional `.ObjectName` suffix from a UE asset path.
fn norm_path(path: &str) -> &str {
    path.split('.').next().unwrap_or(path)
}
