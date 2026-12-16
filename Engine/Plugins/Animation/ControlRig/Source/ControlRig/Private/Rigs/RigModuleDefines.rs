use crate::rig_hierarchy_elements::FRigConnectorSettings;

/// Modular rig global resolution settings matching UE 6 FModularRigSettings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FModularRigSettings {
    pub auto_resolve: bool,
}

impl Default for FModularRigSettings {
    /// Enable automatic secondary connector resolution by default.
    fn default() -> Self {
        Self { auto_resolve: true }
    }
}

/// Module library identifier matching UE 6 FRigModuleIdentifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FRigModuleIdentifier {
    pub name: String,
    pub module_type: String,
}

impl Default for FRigModuleIdentifier {
    /// Initialize with default `"Module"` type string.
    fn default() -> Self {
        Self {
            name: String::new(),
            module_type: "Module".to_string(),
        }
    }
}

impl FRigModuleIdentifier {
    /// Return true when the module has a non-empty name.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty()
    }
}

/// Exposed module connector metadata matching UE 6 FRigModuleConnector.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigModuleConnector {
    pub name: String,
    pub settings: FRigConnectorSettings,
}

impl FRigModuleConnector {
    /// Return true when this connector is the module's primary connector.
    pub fn is_primary(&self) -> bool {
        self.settings.is_primary
    }

    /// Return true when this connector is a secondary connector.
    pub fn is_secondary(&self) -> bool {
        !self.settings.is_primary
    }

    /// Return true when this connector is an optional secondary connector.
    pub fn is_optional(&self) -> bool {
        self.is_secondary() && self.settings.is_optional
    }
}

/// Complete module authoring settings matching UE 6 FRigModuleSettings.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigModuleSettings {
    pub identifier: FRigModuleIdentifier,
    pub icon_path: String,
    pub category: String,
    pub keywords: String,
    pub description: String,
    pub exposed_connectors: Vec<FRigModuleConnector>,
}

impl FRigModuleSettings {
    /// Validate that the module has a valid identifier and optional exposed connectors.
    pub fn is_valid_module(&self, require_exposed_connectors: bool) -> bool {
        self.identifier.is_valid()
            && (!require_exposed_connectors || !self.exposed_connectors.is_empty())
    }

    /// Return the first primary exposed connector if present.
    pub fn find_primary_connector(&self) -> Option<&FRigModuleConnector> {
        self.exposed_connectors.iter().find(|c| c.is_primary())
    }
}

/// Module catalog entry matching UE 6 FRigModuleDescription.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigModuleDescription {
    pub path: String,
    pub settings: FRigModuleSettings,
}

/// ControlRig authoring flavor matching UE 6 EControlRigType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigType {
    #[default]
    IndependentRig = 0,
    RigModule = 1,
    ModularRig = 2,
    Max = 3,
}

/// Serialized reference to a child module asset matching UE 6 FModuleReferenceData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModuleReferenceData {
    pub module_path: String,
    pub referenced_module_asset: String,
}
