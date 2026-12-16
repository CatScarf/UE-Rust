/// Python upgrade script execution mode matching `ENiagaraPythonUpdateScriptReference`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraPythonUpdateScriptReference {
    #[default]
    None,
    ScriptAsset,
    DirectTextEntry,
}

/// Semantic asset version descriptor matching UE `FNiagaraAssetVersion`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraAssetVersion {
    pub major_version: i32,
    pub minor_version: i32,
    pub version_guid: [u32; 4],
    pub is_visible_in_version_selector: bool,
}

impl FNiagaraAssetVersion {
    /// Create a new visible asset version entry.
    pub fn new(major_version: i32, minor_version: i32, version_guid: [u32; 4]) -> Self {
        Self {
            major_version,
            minor_version,
            version_guid,
            is_visible_in_version_selector: true,
        }
    }
}

/// Per-version metadata and upgrade script descriptor matching `FNiagaraVersionDataAccessor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVersionDataAccessor {
    pub object_version: FNiagaraAssetVersion,
    pub version_change_description: String,
    pub is_deprecated: bool,
    pub deprecation_message: String,
    pub update_script_execution_type: ENiagaraPythonUpdateScriptReference,
    pub python_update_script: String,
    pub script_asset_path: String,
    pub update_utility_class: Option<String>,
}

/// Versioned Niagara asset interface matching UE `FNiagaraVersionedObject`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVersionedObject {
    pub versioning_enabled: bool,
    pub exposed_version_guid: [u32; 4],
    pub version_data: Vec<FNiagaraVersionDataAccessor>,
    next_guid_counter: u32,
}

impl FNiagaraVersionedObject {
    /// Return all available versions sorted by `(major_version, minor_version)` (`GetAllAvailableVersions`).
    pub fn get_all_available_versions(&self) -> Vec<FNiagaraAssetVersion> {
        let mut versions: Vec<FNiagaraAssetVersion> = self
            .version_data
            .iter()
            .map(|entry| entry.object_version)
            .collect();
        versions.sort_by_key(|v| (v.major_version, v.minor_version));
        versions
    }

    /// Return mutable metadata accessor for `version_guid` (`GetVersionDataAccessor`).
    pub fn get_version_data_accessor_mut(
        &mut self,
        version_guid: [u32; 4],
    ) -> Option<&mut FNiagaraVersionDataAccessor> {
        self.version_data
            .iter_mut()
            .find(|entry| entry.object_version.version_guid == version_guid)
    }

    /// Return whether multi-versioning is enabled (`IsVersioningEnabled`).
    pub fn is_versioning_enabled(&self) -> bool {
        self.versioning_enabled
    }

    /// Return the currently exposed version matching `GetExposedVersion`.
    pub fn get_exposed_version(&self) -> Option<FNiagaraAssetVersion> {
        self.find_version_data(self.exposed_version_guid).copied()
    }

    /// Find version descriptor by GUID matching `FindVersionData`.
    pub fn find_version_data(&self, version_guid: [u32; 4]) -> Option<&FNiagaraAssetVersion> {
        self.version_data
            .iter()
            .find(|entry| entry.object_version.version_guid == version_guid)
            .map(|entry| &entry.object_version)
    }

    /// Add a new `(major_version, minor_version)` entry and return its GUID (`AddNewVersion`).
    pub fn add_new_version(&mut self, major_version: i32, minor_version: i32) -> [u32; 4] {
        self.next_guid_counter += 1;
        let guid = [
            0x4E49_4147,
            major_version as u32,
            minor_version as u32,
            self.next_guid_counter,
        ];
        self.version_data.push(FNiagaraVersionDataAccessor {
            object_version: FNiagaraAssetVersion::new(major_version, minor_version, guid),
            ..Default::default()
        });
        if self.exposed_version_guid == [0; 4] {
            self.exposed_version_guid = guid;
        }
        guid
    }

    /// Remove a version entry by GUID matching `DeleteVersion`.
    pub fn delete_version(&mut self, version_guid: [u32; 4]) -> bool {
        let before = self.version_data.len();
        self.version_data
            .retain(|entry| entry.object_version.version_guid != version_guid);
        if self.exposed_version_guid == version_guid {
            self.exposed_version_guid = self
                .version_data
                .first()
                .map(|entry| entry.object_version.version_guid)
                .unwrap_or([0; 4]);
        }
        self.version_data.len() != before
    }

    /// Set `version_guid` as the exposed version if present (`ExposeVersion`).
    pub fn expose_version(&mut self, version_guid: [u32; 4]) -> bool {
        if self.find_version_data(version_guid).is_some() {
            self.exposed_version_guid = version_guid;
            true
        } else {
            false
        }
    }

    /// Enable versioning and ensure at least version `1.0` exists (`EnableVersioning`).
    pub fn enable_versioning(&mut self) {
        self.versioning_enabled = true;
        if self.version_data.is_empty() {
            let guid = self.add_new_version(1, 0);
            self.exposed_version_guid = guid;
        }
    }

    /// Disable versioning and keep only `version_guid_to_use` (`DisableVersioning`).
    pub fn disable_versioning(&mut self, version_guid_to_use: [u32; 4]) {
        self.versioning_enabled = false;
        self.version_data
            .retain(|entry| entry.object_version.version_guid == version_guid_to_use);
        self.exposed_version_guid = self
            .version_data
            .first()
            .map(|entry| entry.object_version.version_guid)
            .unwrap_or([0; 4]);
    }
}
