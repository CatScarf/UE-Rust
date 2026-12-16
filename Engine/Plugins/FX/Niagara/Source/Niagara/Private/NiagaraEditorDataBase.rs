/// Saved Niagara graph viewport position and zoom matching UE `FNiagaraGraphViewSettings`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraGraphViewSettings {
    pub location: [f32; 2],
    pub zoom: f32,
    pub is_valid: bool,
}

impl Default for FNiagaraGraphViewSettings {
    /// Construct an invalid zeroed view settings struct matching UE default constructor.
    fn default() -> Self {
        Self {
            location: [0.0, 0.0],
            zoom: 0.0,
            is_valid: false,
        }
    }
}

impl FNiagaraGraphViewSettings {
    /// Construct valid graph view settings at `(location, zoom)`.
    pub fn new(location: [f32; 2], zoom: f32) -> Self {
        Self {
            location,
            zoom,
            is_valid: true,
        }
    }

    /// Return stored graph viewport location (`GetLocation`).
    pub fn get_location(&self) -> [f32; 2] {
        self.location
    }

    /// Return stored zoom factor (`GetZoom`).
    pub fn get_zoom(&self) -> f32 {
        self.zoom
    }

    /// Return whether view settings were explicitly populated (`IsValid`).
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }
}

/// Base editor-only persistent data container matching UE `UNiagaraEditorDataBase`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraEditorDataBase {
    pub owner_id: Option<u64>,
    pub persistent_change_count: u32,
}

impl UNiagaraEditorDataBase {
    /// Record owning runtime object after post-load (`PostLoadFromOwner`).
    pub fn post_load_from_owner(&mut self, owner_id: Option<u64>) {
        self.owner_id = owner_id;
    }

    /// Notify observers of persistent editor data modification (`OnPersistentDataChanged`).
    pub fn broadcast_persistent_data_changed(&mut self) {
        self.persistent_change_count += 1;
    }
}
