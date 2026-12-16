/// Reference to a component spawned by a Niagara Data Channel (`FNDCSpawnedSystemRef`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDCSpawnedSystemRef {
    pub spawned_system_id: Option<u64>,
}

impl FNDCSpawnedSystemRef {
    /// Construct spawned system reference for `component_id`.
    pub fn new(component_id: Option<u64>) -> Self {
        Self {
            spawned_system_id: component_id,
        }
    }
}

/// Data channel read/write location context matching UE `FNDCAccessContext`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDCAccessContext {
    pub owning_component_location: Option<[f64; 3]>,
    pub location: [f64; 3],
    pub override_location: bool,
}

impl FNDCAccessContext {
    /// Return owning component location unless absent or overridden (`GetLocation`).
    pub fn get_location(&self) -> [f64; 3] {
        match self.owning_component_location {
            Some(loc) if !self.override_location => loc,
            _ => self.location,
        }
    }
}

/// Legacy search parameter descriptor matching UE `FNiagaraDataChannelSearchParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraDataChannelSearchParameters {
    pub owning_component_location: Option<[f64; 3]>,
    pub location: [f64; 3],
    pub override_location: bool,
}

impl FNiagaraDataChannelSearchParameters {
    /// Return owning component location unless absent or overridden (`GetLocation`).
    pub fn get_location(&self) -> [f64; 3] {
        match self.owning_component_location {
            Some(loc) if !self.override_location => loc,
            _ => self.location,
        }
    }
}
